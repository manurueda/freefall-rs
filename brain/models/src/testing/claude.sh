printf '%s\n' "$$" >> "$seen/pids"
printf '%s\n' "$@" > "$seen/args"
event() { printf '%s\n' "$1"; }
start() { event '{"type":"system","subtype":"init","tools":[],"mcp_servers":[]}'; }
say() { event '{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"'"$1"'"}}}'; }
stop() { event '{"type":"stream_event","event":{"type":"message_stop"}}'; }
result() { event '{"type":"result","is_error":false,"result":"all"}'; }
fail() { event '{"type":"result","is_error":true,'"$1"'}'; }
hear() { IFS= read -r line && printf '%s\n' "$line" >> "$seen/messages"; }
heard() { event '{"type":"control_response","response":{"subtype":"success"}}'; }
interrupted() { hear; heard; stop; event '{"type":"user"}'; fail '"subtype":"error_during_execution"'; }
wait_for() { for _ in $(seq 3000); do [ -e "$seen/$1" ] && return; sleep 0.01; done; }
looks() { event '{"type":"system","subtype":"init","tools":["WebFetch","WebSearch"],"mcp_servers":[],"permissionMode":"default"}'; }
uses() { event '{"type":"assistant","message":{"id":"msg_'"$1"'","model":"claude-sonnet-5-6","content":[{"type":"tool_use","id":"toolu_'"$1"'","name":"'"$2"'","input":'"$3"'}],"usage":{"input_tokens":2,"cache_creation_input_tokens":633,"cache_read_input_tokens":1669,"cache_creation":{"ephemeral_5m_input_tokens":0,"ephemeral_1h_input_tokens":633},"output_tokens":17}}}'; }
wants() { event '{"type":"control_request","request_id":"r'"$1"'","request":{"subtype":"can_use_tool","tool_name":"'"$2"'","input":'"$3"',"tool_use_id":"toolu_'"$1"'"}}'; }
asks() { uses "$@"; wants "$@"; hear; }
back() { event '{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_'"$1"'","content":'"$2"'}]},"tool_use_result":'"$3"'}'; }
nothing() { event '{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_'"$1"'","content":"'"$2"'","is_error":true}]},"tool_use_result":"Error: '"$2"'"}'; }
over() { event '{"type":"result","subtype":"success","is_error":false,"result":"'"$1"'","total_cost_usd":0.0215386,"modelUsage":{"claude-sonnet-5-6":{"inputTokens":4,"outputTokens":160,"cacheReadInputTokens":3971,"cacheCreationInputTokens":1945,"webSearchRequests":0,"costUSD":0.0097851},"claude-haiku-5-5":{"inputTokens":14045,"outputTokens":698,"cacheReadInputTokens":0,"cacheCreationInputTokens":0,"webSearchRequests":1,"costUSD":0.0117535}}}'; }
n=0
while hear; do
  case "$line" in
    *get_usage*) ps -o nice= -p "$$" > "$seen/nice"; cat "$seen/plan"; continue ;;
    *control_request*) heard; continue ;;
  esac
  n=$((n + 1))
  TURN
done
