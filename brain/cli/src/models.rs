//! `dardo models NAME`: the models that somebody offers. OpenRouter and Vercel have
//! public lists that say much of each; whoever else is asked with the user's key.

use dardo_http::Http;
use dardo_kernel::Config;
use dardo_kernel::config::{Env, split_spec};
use dardo_language::ENGLISH;
use dardo_models::catalog::{Catalog, Listed, Vendor, load};
use dardo_models::offers::look;
use dardo_models::unknown;
use dardo_providers::{Found, NoList, Offered, Provider, Where, find};

use crate::args::Models;
use crate::{Failure, runtime, tell, who};

pub fn run(args: Models, env: Env) -> Result<(), Failure> {
    let config = args.settings.clone().load(env)?;
    let Some(name) = &args.of else {
        return match args.vision || args.tools || args.refresh {
            true => Err(Failure::Usage(
                "whose models? Write a name, such as: dardo models openrouter --vision".into(),
            )),
            false => who::run(config),
        };
    };
    let (vendor, _) = split_spec(name);
    let lines = match Vendor::named(&vendor) {
        Some(vendor) => runtime::run(public(vendor, &args, &config))?,
        None if args.tools || args.refresh => {
            let why = "only the lists of openrouter and vercel know --tools and --refresh";
            return Err(Failure::Usage(why.into()));
        }
        None => {
            let provider = find(&vendor).ok_or_else(|| Failure::Usage(unknown(&vendor).to_string()))?;
            runtime::run(theirs(provider, args.vision, &config))?
        }
    };
    let Some(lines) = lines else { return Ok(()) };
    lines?.into_iter().for_each(tell);
    Ok(())
}

async fn public(vendor: Vendor, args: &Models, config: &Config) -> Result<Vec<String>, Failure> {
    let loaded = load(vendor, config, &Http::new(), args.refresh).await;
    let mut catalog = loaded.map_err(|e| Failure::Other(e.to_string()))?;
    let all = catalog.models.len();
    catalog.keep(args.vision, args.tools);
    Ok(lines(&catalog, all, args.vision, args.tools))
}

/// `all`: how many there are, also those that lack what was asked for.
fn lines(catalog: &Catalog, all: usize, vision: bool, tools: bool) -> Vec<String> {
    let vendor = catalog.vendor.as_str();
    let that = match (vision, tools) {
        (true, true) => " that take images and call tools",
        (true, false) => " that take images",
        (false, true) => " that call tools",
        (false, false) => "",
    };
    let (kept, date, source) = (catalog.models.len(), catalog.date(), &catalog.source);
    let mut lines = vec![format!(
        "{vendor} models{that}: {kept} of {all} (catalog from {date}, {source})"
    )];
    lines.extend(catalog.models.iter().map(|model| line(vendor, model)));
    if !(vision && tools) {
        lines.push(format!("Dardo needs both: dardo models {vendor} --vision --tools"));
    }
    lines
}

fn line(vendor: &str, model: &Listed) -> String {
    let can = match (model.vision, model.tools) {
        (true, true) => "images,tools",
        (true, false) => "images",
        (false, true) => "tools",
        (false, false) => "-",
    };
    let tested = if model.tested { "  tested with Dardo" } else { "" };
    let line = format!("  {vendor}:{:<48} {can:<13}{tested}", model.id);
    line.trim_end().to_owned()
}

async fn theirs(provider: &Provider, vision: bool, config: &Config) -> Result<Vec<String>, Failure> {
    let Provider { id, name, .. } = provider;
    if provider.is_a_plan() {
        let start = provider.start.unwrap_or("MODEL");
        return Ok(vec![format!(
            "{name} has the models of your plan. Name the one that you want: dardo use {id}:MODEL, such as {id}:{start}"
        )]);
    }
    let found = look(provider, config, &Http::new()).await;
    offered(provider, &found, vision).map_err(Failure::Other)
}

/// Some lists say of each model whether it takes images. Of the others nobody knows
/// it here, so none is left out.
fn offered(provider: &Provider, found: &Found, vision: bool) -> Result<Vec<String>, String> {
    let models = match &found.models {
        Ok(models) => models,
        Err(why) => return Err(no_list(provider, why, &found.address)),
    };
    let (id, name) = (provider.id, provider.name);
    let kept: Vec<&Offered> = models
        .iter()
        .filter(|model| !vision || model.sees != Some(false))
        .collect();
    let line = |model: &&Offered| {
        let sees = match model.sees {
            Some(true) => "images",
            Some(false) => "no images",
            None => "",
        };
        let line = format!("  {:<56} {sees}", format!("{id}:{}", model.id));
        line.trim_end().to_owned()
    };
    let mut lines = vec![format!("{name}: {} of {} models", kept.len(), models.len())];
    lines.extend(kept.iter().map(line));
    if vision && kept.iter().any(|model| model.sees.is_none()) {
        lines.push(format!(
            "{name} does not say of all which take images. Dardo needs one that does."
        ));
    }
    lines.extend(provider.but(ENGLISH));
    lines.push(format!("Take one: dardo use {id}:MODEL"));
    Ok(lines)
}

fn no_list(provider: &Provider, why: &NoList, address: &str) -> String {
    let Provider { id, name, .. } = provider;
    match why {
        NoList::Address(why) => provider.no_address(*why, Where::Terminal).to_string(),
        NoList::Key { said, .. } => format!("{name} wants a key, or another one than it got: dardo key {id} ({said})"),
        NoList::Nobody => format!("nothing answers at {address}"),
        NoList::Status(_) | NoList::Other => format!(
            "{name} gives no list of its models at {address} ({why}). You can name one all the same: dardo use \
             {id}:MODEL"
        ),
    }
}

#[cfg(test)]
mod tests {
    use dardo_providers::NoAddress;

    use super::*;

    fn listed(id: &str, vision: bool, tools: bool, tested: bool) -> Listed {
        Listed {
            id: id.into(),
            name: id.into(),
            vision,
            tools,
            context: 1,
            tested,
        }
    }

    fn catalog(models: Vec<Listed>) -> Catalog {
        Catalog {
            vendor: Vendor::OpenRouter,
            fetched_at: 1_800_000_000.0,
            source: "cache".into(),
            models,
        }
    }

    #[test]
    fn a_line_for_each_model_says_what_it_can() {
        let models = vec![
            listed("a/sees", true, true, true),
            listed("a/reads", false, false, false),
            listed("a/draws", true, false, false),
        ];
        assert_eq!(
            lines(&catalog(models), 5, false, false),
            [
                "openrouter models: 3 of 5 (catalog from 2027-01-15 08:00 UTC, cache)",
                "  openrouter:a/sees                                           images,tools   tested with Dardo",
                "  openrouter:a/reads                                          -",
                "  openrouter:a/draws                                          images",
                "Dardo needs both: dardo models openrouter --vision --tools",
            ]
        );
    }

    #[test]
    fn it_says_what_was_asked_for() {
        let first = |vision, tools| lines(&catalog(vec![]), 2, vision, tools).remove(0);
        for (vision, tools, words) in [
            (true, true, "openrouter models that take images and call tools: 0 of 2 "),
            (true, false, "openrouter models that take images: 0 of 2 "),
            (false, true, "openrouter models that call tools: 0 of 2 "),
        ] {
            assert!(first(vision, tools).starts_with(words), "{}", first(vision, tools));
        }
        assert_eq!(lines(&catalog(vec![]), 2, true, true).len(), 1);
    }

    fn found(models: Result<&[(&str, Option<bool>)], NoList>) -> Found {
        let offered = |(id, sees): &(&str, Option<bool>)| Offered {
            id: id.to_string(),
            sees: *sees,
        };
        Found {
            address: "https://api.example/v1".into(),
            models: models.map(|models| models.iter().map(offered).collect()),
        }
    }

    #[test]
    fn a_list_of_their_own_says_who_sees_where_they_say_it() {
        let mistral = find("mistral").unwrap();
        let models = found(Ok(&[("sees", Some(true)), ("reads", Some(false)), ("who-knows", None)]));
        assert_eq!(
            offered(mistral, &models, false).unwrap(),
            [
                "Mistral: 3 of 3 models",
                "  mistral:sees                                             images",
                "  mistral:reads                                            no images",
                "  mistral:who-knows",
                "Take one: dardo use mistral:MODEL",
            ]
        );
        let kept = offered(mistral, &models, true).unwrap();
        assert_eq!(kept[0], "Mistral: 2 of 3 models");
        assert!(!kept.concat().contains("mistral:reads"));
        assert!(kept[3].starts_with("Mistral does not say of all"), "{kept:?}");
        let groq = offered(find("groq").unwrap(), &models, false).unwrap();
        assert_eq!(groq[4], "Groq charges for the whole conversation again at every step.");
    }

    #[test]
    fn where_there_is_no_list_they_read_what_to_do() {
        let groq = find("groq").unwrap();
        for (why, said) in [
            (
                NoList::Key {
                    was_sent: true,
                    said: "HTTP 401".into(),
                },
                "Groq wants a key, or another one than it got: dardo key groq (HTTP 401)",
            ),
            (
                NoList::Address(NoAddress::HasPassword),
                "That address has a name or a password in it. Take it out, and give Dardo the key by itself. Type \
                 “dardo use groq:MODEL --at ADDRESS” in a terminal, then start Dardo again.",
            ),
            (NoList::Nobody, "nothing answers at https://api.example/v1"),
            (
                NoList::Status(404),
                "Groq gives no list of its models at https://api.example/v1 (HTTP 404). You can name one all the \
                 same: dardo use groq:MODEL",
            ),
        ] {
            assert_eq!(offered(groq, &found(Err(why)), false), Err(said.into()));
        }
    }
}
