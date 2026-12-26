//! The Secret Service over D-Bus, by its specification
//! (https://specifications.freedesktop.org/secret-service-spec): what GNOME Keyring,
//! KWallet and KeePassXC answer to.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;
use std::{slice, thread};

use dardo_providers::NotOpen;
use serde::Serialize;
use zbus::Message;
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, Proxy, proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{DynamicDeserialize, DynamicType, OwnedObjectPath, OwnedValue, Value};

const NAME: &str = "org.freedesktop.secrets";
const OBJECT: &str = "/org/freedesktop/secrets";
const SERVICE: &str = "org.freedesktop.Secret.Service";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const ITEM: &str = "org.freedesktop.Secret.Item";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
/// The path of what is not there.
const NOTHING: &str = "/";

/// How long a call may take.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long the user may take to answer their keyring.
const FOR_THE_USER: Duration = Duration::from_secs(120);

/// What is written on an item, and what finds it.
pub type Marks<'a> = HashMap<&'a str, &'a str>;

/// The session it goes through, how it was encrypted there, itself, and what it is.
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

/// One connection. It is there for one question.
pub struct Service(Connection);

impl Service {
    pub fn connect() -> Result<Service, NotOpen> {
        let connection = Builder::session().and_then(|bus| bus.method_timeout(PATIENCE).build());
        // Nobody is signed in to a desktop here, and only that has a keyring.
        connection.map(Service).map_err(|_| NotOpen::NoKeyring)
    }

    /// The items with these marks: those that are open, and those that are locked.
    pub fn find(&self, marks: &Marks) -> Result<(Vec<OwnedObjectPath>, Vec<OwnedObjectPath>), NotOpen> {
        self.call(OBJECT, SERVICE, "SearchItems", &(marks,))
    }

    pub fn marks(&self, item: &OwnedObjectPath) -> Result<HashMap<String, String>, NotOpen> {
        const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
        let marks: OwnedValue = self.call(item, PROPERTIES, "Get", &(ITEM, "Attributes"))?;
        marks.try_into().map_err(|why| said(zbus::Error::Variant(why)))
    }

    /// The keyring may ask the user for its password.
    pub fn unlock(&self, what: &[OwnedObjectPath]) -> Result<(), NotOpen> {
        if what.is_empty() {
            return Ok(());
        }
        let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) = self.call(OBJECT, SERVICE, "Unlock", &(what,))?;
        self.prompt(&prompt).map(|_| ())
    }

    pub fn secret(&self, item: &OwnedObjectPath) -> Result<Vec<u8>, NotOpen> {
        let wanted = (slice::from_ref(item), self.session()?);
        let found: HashMap<OwnedObjectPath, Secret> = self.call(OBJECT, SERVICE, "GetSecrets", &wanted)?;
        let secret = found.into_values().next().map(|(_, _, secret, _)| secret);
        // It leaves out what is still locked.
        secret.ok_or(NotOpen::NoAnswer)
    }

    /// In the place of one with the same marks, if there is one.
    pub fn save(&self, label: &str, marks: &Marks, secret: &[u8]) -> Result<(), NotOpen> {
        let keyring = self.keyring()?;
        self.unlock(slice::from_ref(&keyring))?;
        let about = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(label)),
            ("org.freedesktop.Secret.Item.Attributes", Value::from(marks.clone())),
        ]);
        let not_encrypted: &[u8] = &[];
        let secret = (self.session()?, not_encrypted, secret, "text/plain");
        let (_, prompt): (OwnedObjectPath, OwnedObjectPath) =
            self.call(&keyring, COLLECTION, "CreateItem", &(about, secret, true))?;
        self.prompt(&prompt).map(|_| ())
    }

    pub fn delete(&self, item: &OwnedObjectPath) -> Result<(), NotOpen> {
        let prompt: OwnedObjectPath = self.call(item, ITEM, "Delete", &())?;
        self.prompt(&prompt).map(|_| ())
    }

    /// Where new items go. On a desktop that has no place yet it is made now, and the
    /// user is asked for its password.
    fn keyring(&self) -> Result<OwnedObjectPath, NotOpen> {
        const USUAL: &str = "default";
        let usual: OwnedObjectPath = self.call(OBJECT, SERVICE, "ReadAlias", &(USUAL,))?;
        if usual.as_str() != NOTHING {
            return Ok(usual);
        }
        let about = HashMap::from([(
            "org.freedesktop.Secret.Collection.Label",
            Value::from("Default keyring"),
        )]);
        let (made, prompt): (OwnedObjectPath, OwnedObjectPath) =
            self.call(OBJECT, SERVICE, "CreateCollection", &(about, USUAL))?;
        match self.prompt(&prompt)? {
            Some(made) => made.try_into().map_err(|why| said(zbus::Error::Variant(why))),
            None => Ok(made),
        }
    }

    /// What a secret goes through, as it is: the bus takes it to the keyring and to nobody
    /// else, and whoever could read it on the way could also ask for it.
    fn session(&self) -> Result<OwnedObjectPath, NotOpen> {
        let how = ("plain", Value::from(""));
        let (_, session): (OwnedValue, OwnedObjectPath) = self.call(OBJECT, SERVICE, "OpenSession", &how)?;
        Ok(session)
    }

    /// Lets the keyring ask the user, and waits for what comes of it. `None`: it had
    /// nothing to ask.
    fn prompt(&self, prompt: &OwnedObjectPath) -> Result<Option<OwnedValue>, NotOpen> {
        if prompt.as_str() == NOTHING {
            return Ok(None);
        }
        // Heard before it is asked, so that no answer is missed. On a thread of its own:
        // there may be no answer at all.
        let mut answers = self
            .asks(prompt)
            .and_then(|asks| asks.receive_signal("Completed"))
            .map_err(said)?;
        let (sender, answer) = mpsc::channel();
        let wait = move || _ = sender.send(answers.next());
        let thread = thread::Builder::new().name("dardo-keyring".into()).spawn(wait);
        thread.map_err(|why| NotOpen::Says(why.to_string()))?;
        // No window of ours that it would belong to.
        let () = self.call(prompt, PROMPT, "Prompt", &("",))?;
        answered(answer.recv_timeout(FOR_THE_USER).ok().flatten()).map(Some)
    }

    fn asks<'a>(&self, prompt: &'a OwnedObjectPath) -> zbus::Result<Proxy<'a>> {
        proxy::Builder::<Proxy>::new(&self.0)
            .destination(NAME)?
            .path(prompt)?
            .interface(PROMPT)?
            .cache_properties(CacheProperties::No)
            .build()
    }

    fn call<B, R>(&self, path: &str, interface: &str, method: &str, body: &B) -> Result<R, NotOpen>
    where
        B: Serialize + DynamicType,
        R: for<'d> DynamicDeserialize<'d>,
    {
        let answer = self.0.call_method(Some(NAME), path, Some(interface), method, body);
        answer.and_then(|answer| answer.body().deserialize()).map_err(said)
    }
}

/// What came of a question to the user. `None`: they did not answer in time.
fn answered(answer: Option<Message>) -> Result<OwnedValue, NotOpen> {
    let answer = answer.ok_or(NotOpen::NoAnswer)?;
    let (is_dismissed, result): (bool, OwnedValue) = answer.body().deserialize().map_err(said)?;
    match is_dismissed {
        true => Err(NotOpen::NoAnswer),
        false => Ok(result),
    }
}

fn said(why: zbus::Error) -> NotOpen {
    match why {
        zbus::Error::MethodError(name, ..) if name.ends_with(".ServiceUnknown") => NotOpen::NoKeyring,
        why => NotOpen::Says(format!("Your keyring says: {why}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How a keyring tells that its question is over.
    fn completed(is_dismissed: bool) -> Message {
        let signal = Message::signal("/org/freedesktop/secrets/prompt/1", PROMPT, "Completed").unwrap();
        signal.build(&(is_dismissed, Value::from("opened"))).unwrap()
    }

    #[test]
    fn a_question_that_they_close_or_do_not_answer_opens_nothing() {
        for answer in [None, Some(completed(true))] {
            assert_eq!(answered(answer), Err(NotOpen::NoAnswer));
        }
        let result = answered(Some(completed(false))).unwrap();
        assert_eq!(String::try_from(result).unwrap(), "opened");
    }

    #[test]
    fn a_desktop_without_a_keyring_is_told_from_a_keyring_that_says_no() {
        let error = |name: &str, why: &str| {
            let name = name.try_into().unwrap();
            said(zbus::Error::MethodError(name, Some(why.into()), completed(false)))
        };
        let unknown = "org.freedesktop.DBus.Error.ServiceUnknown";
        let why = "The name org.freedesktop.secrets was not provided by any .service files";
        assert_eq!(error(unknown, why), NotOpen::NoKeyring);
        let locked = "org.freedesktop.Secret.Error.IsLocked";
        let says = format!("Your keyring says: {locked}: it is locked.");
        assert_eq!(error(locked, "it is locked"), NotOpen::Says(says));
    }
}
