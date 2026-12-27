//! MCP adapter and wire-contract regression tests.

use super::*;
use crate::catalog::list as tools;
use crate::tools::{agents_result, ports_result};
use holdmap_core::agents::AgentsReport;

fn call(msg: Value) -> Value {
    let response = handle(msg.clone()).expect("response");
    if msg["method"] == "tools/call" && response["result"]["isError"] == false {
        let definition = catalog::definition(msg["params"]["name"].as_str().unwrap()).unwrap();
        validation::validate(
            &response["result"]["structuredContent"],
            &definition["outputSchema"],
        )
        .expect("successful result satisfies the published output contract");
        let text = response["result"]["content"][1]["text"].as_str().unwrap();
        let serialized: Value = serde_json::from_str(text)
            .expect("backwards-compatible text block contains valid JSON");
        assert!(serialized.is_object());
        // serde_json without float_roundtrip can parse a CPU f64 one ULP differently.
        // Compare the serialized contract directly without dumping live process data.
        assert_eq!(
            text,
            serde_json::to_string(&response["result"]["structuredContent"]).unwrap()
        );
    }
    response
}

#[test]
fn discover_and_stateless_2026_requests_work_without_initialize() {
    let discovered = call(json!({"jsonrpc":"2.0","id":1,"method":"server/discover","params":{}}));
    assert!(discovered["result"]["supportedVersions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "2026-07-28"));
    let listed = call(json!({
        "jsonrpc":"2.0","id":2,"method":"tools/list",
        "params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}
    }));
    assert!(listed["result"]["tools"].as_array().unwrap().len() >= 22);
    assert_eq!(
        listed["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "holdmap"
    );
}

#[test]
fn initialize_negotiates_version() {
    let r = call(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}),
    );
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r["result"]["serverInfo"]["name"], "holdmap");
    let r = call(
        json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}),
    );
    assert_eq!(r["result"]["protocolVersion"], SUPPORTED_VERSIONS[0]);
}

#[test]
fn notifications_get_no_response() {
    assert!(handle(json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
}

#[test]
fn lists_tools_with_annotations() {
    let r = call(json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}));
    let tools = r["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 22);
    let stop = tools.iter().find(|t| t["name"] == "stop_port").unwrap();
    assert_eq!(stop["annotations"]["destructiveHint"], true);
    assert_eq!(stop["annotations"]["idempotentHint"], false);
    // Directories such as OpenAI's reject a tool unless all four hints are explicit booleans.
    for tool in tools {
        let description = tool["description"].as_str().unwrap_or_default();
        assert!(
            !description.trim().is_empty(),
            "{} lacks a description",
            tool["name"]
        );
        // Clients send every description with every request; detail belongs in the guide.
        assert!(
            description.chars().count() <= 600,
            "{}'s description is {} characters; move detail to holdmap://guide",
            tool["name"],
            description.chars().count()
        );
        for hint in [
            "readOnlyHint",
            "destructiveHint",
            "idempotentHint",
            "openWorldHint",
        ] {
            assert!(
                tool["annotations"][hint].is_boolean(),
                "{} lacks {hint}",
                tool["name"]
            );
        }
        let read_only = tool["annotations"]["readOnlyHint"] == true;
        assert_eq!(
            tool["annotations"]["destructiveHint"] == false,
            read_only,
            "{}",
            tool["name"]
        );
        assert_eq!(
            tool["annotations"]["openWorldHint"], false,
            "{}",
            tool["name"]
        );
    }
}

/// Static scanners read catalog.rs as text, so each tool entry there holds only its name,
/// title, description and all four annotations; field descriptions live in schemas.rs and can't
/// be mistaken for a tool description.
#[test]
fn catalog_source_has_one_description_and_four_hints_per_tool() {
    // Windows checkouts may convert the source to CRLF line endings.
    let source = include_str!("catalog.rs").replace("\r\n", "\n");
    let list = &source[..source.find("\n    ]);").expect("end of the tool list")];
    let entries: Vec<&str> = list
        .split("\n        {\n            \"name\": ")
        .skip(1)
        .collect();
    assert_eq!(entries.len(), 22);
    for entry in entries {
        assert_eq!(entry.matches("\"description\"").count(), 1, "{entry}");
        assert!(
            !entry.contains("inputSchema") && !entry.contains("properties"),
            "{entry}"
        );
        for hint in [
            "readOnlyHint",
            "destructiveHint",
            "idempotentHint",
            "openWorldHint",
        ] {
            assert_eq!(entry.matches(hint).count(), 1, "{hint} in {entry}");
        }
    }
}

#[test]
fn unknown_method_and_tool() {
    assert_eq!(
        call(json!({"jsonrpc":"2.0","id":4,"method":"nope"}))["error"]["code"],
        -32601
    );
    assert_eq!(
        call(json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"nope"}}))
            ["error"]["code"],
        -32602
    );
}

#[test]
fn find_free_port_and_explain() {
    let r = call(
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"find_free_port","arguments":{}}}),
    );
    let port = r["result"]["structuredContent"]["port"].as_u64().unwrap();
    assert!(port > 0);
    let r = call(
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"explain_port","arguments":{"port":port}}}),
    );
    assert_eq!(r["result"]["structuredContent"]["status"], "free");
    let inspect = call(
        json!({"jsonrpc":"2.0","id":71,"method":"tools/call","params":{"name":"inspect_port","arguments":{"port":port}}}),
    );
    assert_eq!(inspect["result"]["structuredContent"]["status"], "free");
    assert_eq!(
        inspect["result"]["structuredContent"]["headline"],
        r["result"]["structuredContent"]["headline"]
    );
    let r = call(
        json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"explain_port","arguments":{"port":0}}}),
    );
    assert_eq!(r["result"]["isError"], true);
}

#[test]
fn refuses_to_stop_own_test_process() {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    let r = call(
        json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":port}}}),
    );
    assert_eq!(r["result"]["isError"], true);
    assert!(r["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Refused"));
}

#[test]
fn protected_processes_cannot_be_unlocked_by_an_agent() {
    let stop = tools()
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "stop_port")
        .cloned()
        .unwrap();
    assert!(stop["inputSchema"]["properties"]["allow_protected"].is_null());
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    // Unsupported flags fail validation before inspecting or signalling the owner.
    let r = call(
        json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":port,"allow_protected":true,"allow_non_dev":true,"force":true}}}),
    );
    assert_eq!(r["result"]["isError"], true);
    assert!(r["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Unknown argument `allow_protected`"));
    assert!(l.local_addr().is_ok());
}

#[test]
fn explain_includes_details() {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    let _client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let r = call(
        json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"explain_port","arguments":{"port":port}}}),
    );
    let v = &r["result"]["structuredContent"];
    assert_eq!(v["details"][0]["bind_risk"]["level"], "low");
    assert!(v["details"][0]["tree"]["process"]["pid"].as_u64().is_some());
    assert!(r["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Bind risk"));
}

#[test]
fn serve_loop_round_trip() {
    let input = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\nnot json\n";
    let mut out = Vec::new();
    serve(&input[..], &mut out).unwrap();
    let lines: Vec<&str> = std::str::from_utf8(&out).unwrap().lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("\"result\":{}"));
    assert!(lines[1].contains("-32700"));
}

#[test]
fn topology_and_cluster_plan_are_read_only() {
    let tools = tools();
    for name in [
        "get_topology",
        "plan_cluster_stop",
        "list_agents",
        "inspect_port",
        "get_agent_flow",
    ] {
        let t = tools
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap();
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{name}");
    }
    let r = call(
        json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"get_topology","arguments":{"all":true,"format":"mermaid"}}}),
    );
    assert!(r["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .starts_with("flowchart LR"));
    assert!(r["result"]["structuredContent"]["nodes"].is_array());
    let r = call(
        json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"plan_cluster_stop","arguments":{"cluster":"nope"}}}),
    );
    assert!(r["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("No cluster named"));
}

#[test]
fn list_agents_returns_a_report() {
    let r = call(
        json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"list_agents","arguments":{"agent":"no-such-agent"}}}),
    );
    assert_eq!(r["result"]["isError"], false);
    assert_eq!(r["result"]["structuredContent"]["agents"], json!([]));
    assert!(r["result"]["structuredContent"]["limits"].is_array());
    assert!(r["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .starts_with("No agents or developer tools match \"no-such-agent\"."));
}

#[test]
fn get_agent_flow_is_payload_free_and_accepts_the_same_agent_filter() {
    let r = call(
        json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"get_agent_flow","arguments":{"agent":"no-such-agent"}}}),
    );
    assert_eq!(r["result"]["isError"], false);
    let data = &r["result"]["structuredContent"];
    assert!(data["nodes"].is_array());
    assert!(data["edges"].is_array());
    assert!(data["limits"].is_array());
    assert_eq!(data["omitted_nodes"], 0);
    assert_eq!(data["omitted_edges"], 0);
    let text = r["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Observed agent connections"));
    assert!(text.contains("tool calls and payloads are not included"));
    let serialized = serde_json::to_string(data).unwrap();
    assert!(!serialized.contains("cmdline"));
    assert!(!serialized.contains("private-"));
}

#[test]
fn agent_flow_discovery_describes_and_validates_relationship_evidence() {
    let schema = &catalog::definition("get_agent_flow").unwrap()["outputSchema"];
    let mut node = json!({
        "id":"process:42:7", "kind":"agent", "label":"Fixture agent",
        "agent_id":"agent:42", "pid":42, "start_token":7, "entry_id":null,
        "address":null, "port":null, "protocol":null, "tool_kind":null,
        "evidence":"observed"
    });
    let edge = json!({
        "id":"fixture-edge", "from":"process:42:7", "to":"process:43:8",
        "kind":"parent", "evidence":"observed", "connections":0, "source_pids":[]
    });
    let mut child = node.clone();
    child["id"] = json!("process:43:8");
    child["pid"] = json!(43);
    child["start_token"] = json!(8);
    child["kind"] = json!("process");
    let mut data = json!({
        "taken_at_ms":7, "nodes":[node, child], "edges":[edge],
        "limits":["Fixture visibility limit."], "omitted_nodes":0, "omitted_edges":0
    });
    let _: holdmap_core::agents::AgentFlowReport = serde_json::from_value(data.clone()).unwrap();
    validation::validate(&data, schema).unwrap();
    for kind in ["agent", "tool", "process", "listener", "remote", "unknown"] {
        node["kind"] = json!(kind);
        data["nodes"][0] = node.clone();
        validation::validate(&data, schema).unwrap();
    }
    for kind in ["parent", "owns_listener", "tcp"] {
        data["edges"][0]["kind"] = json!(kind);
        for evidence in ["observed", "inferred", "unknown"] {
            data["edges"][0]["evidence"] = json!(evidence);
            validation::validate(&data, schema).unwrap();
        }
    }
    for (collection, key, value) in [
        ("nodes", "kind", json!("tool_call")),
        ("nodes", "evidence", json!("confirmed_invocation")),
        ("nodes", "port", json!(65536)),
        ("nodes", "tool_kind", json!("confirmed_mcp")),
        ("nodes", "command", json!("excluded fixture content")),
        ("edges", "kind", json!("tool_call")),
        ("edges", "connections", json!(-1)),
        ("edges", "source_pids", json!(["42"])),
    ] {
        let mut invalid = data.clone();
        invalid[collection][0][key] = value;
        assert!(
            validation::validate(&invalid, schema).is_err(),
            "flow contract must reject invalid {collection}.{key}"
        );
    }
    for collection in ["nodes", "edges"] {
        let properties = schema["properties"][collection]["items"]["properties"]
            .as_object()
            .expect("flow discovery describes each serialized field");
        for key in data[collection][0].as_object().unwrap().keys() {
            assert!(properties.contains_key(key));
            let mut invalid = data.clone();
            invalid[collection][0].as_object_mut().unwrap().remove(key);
            assert!(validation::validate(&invalid, schema).is_err());
        }
    }
}

fn agents_fixture() -> AgentsReport {
    serde_json::from_value(json!({
            "platform": "linux", "taken_at_ms": 7, "limits": ["Chats are never read."],
            "agents": [{
                "id": "agent:42", "product": "claude-code", "name": "Claude Code", "vendor": "Anthropic",
                "kind": "cli", "pid": 42, "process_name": "claude", "command": "claude", "started_at": 0,
                "parent": null, "memory_bytes": 1048576, "cpu_percent": 25.5,
                "processes": [{
                    "pid": 42, "ppid": 1, "name": "claude", "command": "claude", "role": "agent",
                    "cwd": "/srv/shop-web", "memory_bytes": 1048576, "cpu_percent": 25.5
                }],
                "more_processes": 3, "process_ids": [42, 43, 44, 45],
                "tools": [{
                    "pid": 43, "ppid": 42, "name": "filesystem-mcp", "kind": "mcp_server",
                    "command": "node filesystem-mcp --token=[redacted]", "cwd": "/srv/shop-web",
                    "evidence": "inferred", "ports": [], "memory_bytes": 1024, "cpu_percent": 1.0
                }],
                "more_tools": 2,
                "folders": [{
                    "path": "/srv/shop-web", "label": "shop-web", "project": null, "source": "agent",
                    "evidence": "observed", "pids": [42], "privacy_area": null, "note": null
                }, {
                    "path": "/srv/old-project", "label": "old-project", "project": null, "source": "recent",
                    "evidence": "inferred", "pids": [], "privacy_area": null, "note": null
                }],
                "more_folders": 3, "ports": [], "links": [], "more_links": 4,
                "access": {"user": "dev", "uid": 1000, "root": false, "mine": true, "facts": []}
            }]
        })).expect("agent report fixture")
}

#[test]
fn agent_queries_use_core_ownership_folder_and_tool_matching() {
    for query in ["45", "shop-web", "filesystem-mcp", "anthropic"] {
        let (_, data) = agents_result(agents_fixture(), &json!({"agent": query}));
        assert_eq!(data["agents"][0]["id"], "agent:42", "query {query}");
    }
    let (_, data) = agents_result(agents_fixture(), &json!({"agent": "no-such-tool"}));
    assert_eq!(data["agents"], json!([]));
}

#[test]
fn agent_summary_reports_stdio_tools_resources_and_omissions() {
    let (text, data) = agents_result(agents_fixture(), &json!({}));
    assert!(text.contains("works in shop-web; 3 tools; 0 ports; 4 connection targets; 4 processes; 25.5% CPU; 1.0 MB"), "{text}");
    assert!(!text.contains("works in shop-web, old-project"));
    assert!(text.contains("filesystem-mcp (pid 43): MCP server · inferred · no listening ports"));
    assert!(text.contains("Not listed: 2 tools, 3 folders, 3 processes, 4 connection targets."));
    assert_eq!(
        data["agents"][0]["tools"][0]["command"],
        "node filesystem-mcp --token=[redacted]"
    );
    assert_eq!(data["agents"][0]["process_ids"], json!([42, 43, 44, 45]));
    assert_eq!(data["limits"], json!(["Chats are never read."]));
}

#[test]
fn capability_inventory_survives_mcp_projection_without_becoming_runtime_evidence() {
    let mut report = agents_fixture();
    report.agents[0].capabilities = serde_json::from_value(json!({
        "inspected": true,
        "mcp_servers": [{"id":"configured:design","name":"design","scope":"project","source_path":"/srv/shop-web/.mcp.json","project_path":"/srv/shop-web","transport":"http","enabled":false,"evidence":"observed"}],
        "skills": [{"id":"skill:review","name":"review","declared_name":"review","description":"Review UI behavior.","scope":"user","source_path":"/home/dev/.claude/skills/review/SKILL.md","project_path":null,"evidence":"observed"}],
        "more_mcp_servers": 1, "more_skills": 2,
        "limits": ["Loading and skill activation are unknown."]
    })).unwrap();
    let (text, data) = agents_result(report, &json!({"include_capabilities":true}));
    assert!(text.contains("Configuration/installation does not establish loading or use."));
    assert!(text.contains("disabled in configuration"));
    assert!(text.contains("Skill folder review: user"));
    assert!(text.contains("Purpose metadata: Review UI behavior."));
    assert!(text.contains("Inventory omitted: 1 MCP definitions, 2 skills."));
    assert_eq!(
        data["agents"][0]["capabilities"]["mcp_servers"][0]["enabled"],
        false
    );
    assert_eq!(
        data["agents"][0]["capabilities"]["skills"][0]["description"],
        "Review UI behavior."
    );
    assert_eq!(data["agents"][0]["tools"].as_array().unwrap().len(), 1);
    validation::validate(
        &data,
        &catalog::definition("list_agents").unwrap()["outputSchema"],
    )
    .unwrap();
}

#[test]
fn empty_agent_results_preserve_collection_limits_and_filter_context() {
    let report = AgentsReport {
        limits: vec!["The process table could not be collected.".into()],
        ..AgentsReport::default()
    };
    let (text, data) = agents_result(report.clone(), &json!({}));
    assert!(text.starts_with("No agents or developer tools running."));
    assert!(text.contains("Note: The process table could not be collected."));
    assert_eq!(
        data["limits"],
        json!(["The process table could not be collected."])
    );
    let (filtered, _) = agents_result(report, &json!({"agent": "shop-web"}));
    assert!(filtered.starts_with("No agents or developer tools match \"shop-web\"."));
    assert!(filtered.contains("Note: The process table could not be collected."));
}

#[test]
fn empty_partial_port_results_preserve_warnings_and_scan_metadata() {
    let snapshot = holdmap_core::Snapshot {
        entries: vec![],
        hidden_sockets: 0,
        platform: "fixture-platform".into(),
        taken_at_ms: 1234,
        scan_ms: 2,
        docker_available: false,
        warnings: vec![
            "Process metadata could not be collected.".into(),
            "IPv6 socket table unavailable.".into(),
        ],
    };
    let (text, data) = ports_result(&snapshot, &json!({"protocol": "tcp"}));
    assert!(text.starts_with("0 ports in use."));
    for warning in &snapshot.warnings {
        assert!(text.contains(&format!("Warning: {warning}")));
    }
    assert_eq!(data["ports"], json!([]));
    assert_eq!(data["hidden_sockets"], 0);
    assert_eq!(data["warnings"], json!(snapshot.warnings));
    assert_eq!(data["platform"], "fixture-platform");
    assert_eq!(data["taken_at_ms"], 1234);
    let definition = catalog::definition("list_ports").unwrap();
    validation::validate(&data, &definition["outputSchema"])
        .expect("partial result satisfies output contract");
}

#[test]
fn invalid_tool_arguments_return_actionable_errors() {
    let invalid = [
        ("list_ports", json!({"query": 3000})),
        ("list_ports", json!({"dev_only": "true"})),
        ("list_ports", json!({"protocol": "icmp"})),
        ("list_ports", json!({"typo": true})),
        ("explain_port", json!({})),
        ("explain_port", json!({"port": -1})),
        ("explain_port", json!({"port": 65536})),
        ("explain_port", json!({"port": 3000.5})),
        ("inspect_port", json!({})),
        ("inspect_port", json!({"port": 0})),
        ("get_agent_flow", json!({"agent": 42})),
        ("get_agent_flow", json!({"typo": true})),
        ("find_free_port", json!({"near": "3000"})),
        ("find_free_port", json!({"near": 0})),
        ("find_free_port", json!({"near": 65536})),
        ("wait_for_port", json!({"port": 3000, "timeout_s": 0.01})),
        ("wait_for_port", json!({"port": 3000, "timeout_s": 600.1})),
        ("wait_for_port", json!({"port": 3000, "timeout_s": "30"})),
        ("wait_for_port", json!({"port": 3000, "until_free": "true"})),
        ("get_topology", json!({"all": "true"})),
        ("get_topology", json!({"format": "html"})),
        ("list_agents", json!({"agent": 42})),
        ("list_agents", json!({"include_capabilities": "true"})),
        (
            "list_agents",
            json!({"include_capabilities": "/private/config.json"}),
        ),
        ("stop_agent_ports", json!({})),
        ("stop_agent_ports", json!({"agent": 42})),
        ("stop_agent_ports", json!({"agent": ""})),
        (
            "stop_agent_ports",
            json!({"agent": "codex", "allow_non_dev": true}),
        ),
        ("plan_cluster_stop", json!({})),
        ("plan_cluster_stop", json!({"cluster": ""})),
        ("plan_cluster_stop", json!({"cluster": null})),
    ];
    for (name, arguments) in invalid {
        let response = call(
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}}),
        );
        assert_eq!(response["result"]["isError"], true, "{name}: {arguments}");
        assert!(response["result"]["content"][0]["text"].as_str().is_some());
        assert!(response["result"].get("structuredContent").is_none());
    }
}

#[test]
fn non_object_tool_arguments_are_protocol_errors_in_every_version() {
    for version in SUPPORTED_VERSIONS {
        let mut session = Session::default();
        session.handle(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":version}}));
        for arguments in [json!([]), Value::Null, json!(true), json!("{}"), json!(123)] {
            let response = session.handle(
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_ports","arguments":arguments}}),
            ).unwrap();
            assert_eq!(response["error"]["code"], -32602);
            assert!(response.get("result").is_none());
            assert_eq!(response["id"], 2);
            assert_eq!(
                response["error"]["message"],
                "tools/call arguments must be an object"
            );
        }
    }
}

#[test]
fn malformed_stop_flags_never_reach_execution() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    for flag in ["dry_run", "force", "allow_non_dev"] {
        for invalid in [json!("true"), json!(1), Value::Null] {
            let mut arguments = json!({"port": address.port()});
            arguments[flag] = invalid;
            let response = call(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stop_port","arguments":arguments}}),
            );
            assert_eq!(response["result"]["isError"], true);
            let message = response["result"]["content"][0]["text"].as_str().unwrap();
            assert_eq!(message, format!("`arguments.{flag}` must be boolean"));
            // The validation response, rather than a policy refusal, proves that execution
            // has not progressed to planning; the live listener remains available too.
            assert!(std::net::TcpStream::connect(address).is_ok());
        }
    }
}

#[test]
fn discovery_schemas_are_closed_and_describe_real_result_fields() {
    let definitions = tools();
    for tool in definitions.as_array().unwrap() {
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        assert_eq!(tool["outputSchema"]["type"], "object");
        assert!(
            tool["outputSchema"]["properties"].is_object()
                || tool["outputSchema"]["anyOf"].is_array()
        );
        for (key, property) in tool["inputSchema"]["properties"].as_object().unwrap() {
            if let Some(default) = property.get("default") {
                let mut arguments = json!({});
                arguments[key] = default.clone();
                if tool["inputSchema"]["required"]
                    .as_array()
                    .is_some_and(|keys| keys.contains(&json!("port")))
                {
                    arguments["port"] = json!(3000);
                }
                if tool["inputSchema"]["required"]
                    .as_array()
                    .is_some_and(|keys| keys.contains(&json!("agent")))
                {
                    arguments["agent"] = json!("codex");
                }
                if tool["inputSchema"]["required"]
                    .as_array()
                    .is_some_and(|keys| keys.contains(&json!("file")))
                {
                    arguments["file"] = json!("/tmp/.holdmap.toml");
                }
                if tool["inputSchema"]["required"]
                    .as_array()
                    .is_some_and(|keys| keys.contains(&json!("action")))
                {
                    arguments["action"] = json!("start");
                }
                if tool["inputSchema"]["required"]
                    .as_array()
                    .is_some_and(|keys| keys.contains(&json!("worktree")))
                {
                    arguments["worktree"] = json!("main");
                }
                validation::validate(&arguments, &tool["inputSchema"])
                    .expect("published defaults are valid");
            }
        }
    }
    let agents = catalog::definition("list_agents").unwrap();
    validation::validate(
        &serde_json::to_value(agents_fixture()).unwrap(),
        &agents["outputSchema"],
    )
    .unwrap();
    assert!(
        agents["outputSchema"]["properties"]["agents"]["items"]["properties"]["process_ids"]
            .is_object()
    );
    assert!(
        catalog::definition("list_ports").unwrap()["outputSchema"]["properties"]["ports"]["items"]
            ["properties"]["protected"]
            .is_object()
    );
}

#[test]
fn stop_schema_requires_confirmation_in_preview_and_accepts_execution_reports() {
    let schema = &catalog::definition("stop_port").unwrap()["outputSchema"];
    let plan = holdmap_core::ActionPlan {
        target: ":3000".into(),
        owners: vec![],
        summary: "No owner".into(),
        steps: vec![],
        blocked: None,
        warnings: vec![],
        risk: holdmap_core::Risk::Low,
        allow_protected: false,
    };
    let mut preview = serde_json::to_value(plan).unwrap();
    assert!(validation::validate(&preview, schema).is_err());
    preview["confirmation_id"] = json!("session-1");
    preview["confirmation_expires_in_s"] = json!(300);
    validation::validate(&preview, schema).unwrap();
    validation::validate(
        &serde_json::to_value(holdmap_core::StopReport::default()).unwrap(),
        schema,
    )
    .unwrap();
}

#[test]
fn rejects_invalid_rpc_envelopes_without_dispatching() {
    for message in [
        json!([]),
        json!(null),
        json!(42),
        json!({}),
        json!({"id":1,"method":"ping"}),
        json!({"jsonrpc":"1.0","id":1,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":null,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":{},"method":"ping"}),
        json!({"jsonrpc":"2.0","id":1,"method":42}),
        json!({"jsonrpc":"2.0","id":1,"method":"ping","params":[]}),
        json!({"jsonrpc":"2.0","id":1,"method":"ping","params":null}),
    ] {
        assert_eq!(
            handle(message.clone()).unwrap()["error"]["code"],
            -32600,
            "{message}"
        );
    }
    assert!(handle(json!({"jsonrpc":"2.0","method":"unknown_notification"})).is_none());
    assert_eq!(
        call(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{}}))["error"]["code"],
        -32602
    );
}

fn stdio(messages: &[Value]) -> Vec<Value> {
    let input = messages
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let mut output = Vec::new();
    serve(input.as_bytes(), &mut output).unwrap();
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn stdio_negotiation_preserves_legacy_wire_contracts() {
    for version in SUPPORTED_VERSIONS {
        let responses = stdio(&[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":version}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"find_free_port"}}),
        ]);
        let modern = *version >= "2025-06-18";
        assert_eq!(responses[0]["result"]["protocolVersion"], *version);
        let tool = &responses[1]["result"]["tools"][0];
        assert_eq!(tool.get("title").is_some(), modern);
        assert_eq!(tool.get("outputSchema").is_some(), modern);
        assert_eq!(tool.get("annotations").is_some(), *version >= "2025-03-26");
        assert_eq!(
            responses[2]["result"].get("structuredContent").is_some(),
            modern
        );
        assert!(serde_json::from_str::<Value>(
            responses[2]["result"]["content"][1]["text"]
                .as_str()
                .unwrap()
        )
        .unwrap()["port"]
            .as_u64()
            .is_some());
    }
}

#[test]
fn modern_sessions_reject_batches_legacy_sessions_support_them() {
    for version in SUPPORTED_VERSIONS {
        let responses = stdio(&[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":version}}),
            json!([{"jsonrpc":"2.0","id":2,"method":"ping"}]),
        ]);
        if *version >= "2025-06-18" {
            assert_eq!(responses[1]["error"]["code"], -32600);
        } else {
            assert_eq!(responses[1][0]["id"], 2);
            assert_eq!(responses[1][0]["result"], json!({}));
        }
    }
}

#[test]
fn discovery_resources_and_prompts_are_available_through_rpc() {
    let initialize = call(
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":SUPPORTED_VERSIONS[0]}}),
    );
    assert_eq!(
        initialize["result"]["capabilities"]["resources"],
        json!({"subscribe": false, "listChanged": false})
    );
    assert_eq!(
        initialize["result"]["capabilities"]["prompts"],
        json!({"listChanged": false})
    );
    assert!(initialize["result"]["instructions"]
        .as_str()
        .unwrap()
        .contains("list_agents"));
    let resources = call(json!({"jsonrpc":"2.0","id":2,"method":"resources/list"}));
    assert_eq!(
        resources["result"]["resources"][0]["uri"],
        "holdmap://guide"
    );
    assert_eq!(
        call(json!({"jsonrpc":"2.0","id":3,"method":"resources/templates/list"}))["result"]
            ["resourceTemplates"],
        json!([])
    );
    let guide = call(
        json!({"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"holdmap://guide"}}),
    );
    assert_eq!(guide["result"]["contents"][0]["uri"], "holdmap://guide");
    for params in [json!({}), json!({"uri": 1}), json!({"uri": ""})] {
        assert_eq!(
            call(json!({"jsonrpc":"2.0","id":5,"method":"resources/read","params":params}))
                ["error"]["code"],
            -32602
        );
    }
    assert_eq!(
        call(
            json!({"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"holdmap://unknown"}})
        )["error"]["code"],
        -32002
    );
    let prompts = call(json!({"jsonrpc":"2.0","id":7,"method":"prompts/list"}));
    assert_eq!(prompts["result"]["prompts"].as_array().unwrap().len(), 3);
    let prompt = call(
        json!({"jsonrpc":"2.0","id":8,"method":"prompts/get","params":{"name":"inspect_agents","arguments":{"agent":"codex"}}}),
    );
    assert_eq!(prompt["result"]["messages"][0]["role"], "user");
    assert_eq!(
        call(json!({"jsonrpc":"2.0","id":9,"method":"prompts/get","params":{"name":"unknown"}}))
            ["error"]["code"],
        -32602
    );
}

#[test]
fn misplaced_stop_flags_and_malformed_metadata_are_rejected() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let response = call(
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":address.port()},"dry_run":true}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    assert!(response["error"]["message"]
        .as_str()
        .unwrap()
        .contains("inside arguments"));
    assert!(std::net::TcpStream::connect(address).is_ok());
    let response = call(
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"find_free_port","_meta":[]}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    let response = call(
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"find_free_port","_meta":{"progressToken":"check"}}}),
    );
    assert_eq!(response["result"]["isError"], false);
}

#[test]
fn integer_ports_follow_json_schema_without_rounding() {
    let definition = catalog::definition("find_free_port").unwrap();
    validation::validate(&json!({"near": 3000.0}), &definition["inputSchema"]).unwrap();
    assert!(validation::validate(&json!({"near": 3000.1}), &definition["inputSchema"]).is_err());
}

#[test]
fn empty_batches_are_invalid_in_every_supported_session() {
    for version in SUPPORTED_VERSIONS {
        let responses = stdio(&[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":version}}),
            json!([]),
        ]);
        assert_eq!(responses.len(), 2);
        assert_eq!(responses[1]["error"]["code"], -32600);
        if *version >= "2025-11-25" {
            assert!(responses[1].get("id").is_none());
        } else {
            assert_eq!(responses[1]["id"], Value::Null);
            assert!(responses[1].get("id").is_some());
        }
    }
}

#[test]
fn request_envelope_controls_metadata_tokens_and_tasks_are_validated() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let response = call(
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":address.port()}},"dry_run":true}),
    );
    assert_eq!(response["error"]["code"], -32600);
    assert_eq!(response["id"], 1);
    assert!(response["error"]["message"]
        .as_str()
        .unwrap()
        .contains("params.arguments"));
    assert!(std::net::TcpStream::connect(address).is_ok());
    for token in [json!(true), Value::Null, json!([]), json!({})] {
        let response = call(
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":address.port()},"_meta":{"progressToken":token}}}),
        );
        assert_eq!(response["error"]["code"], -32602);
        assert!(std::net::TcpStream::connect(address).is_ok());
    }
    let response = call(
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":address.port()},"task":{"ttl":60000}}}),
    );
    assert_eq!(response["error"]["code"], -32602);
    assert!(response["error"]["message"]
        .as_str()
        .unwrap()
        .contains("not supported"));
    assert!(std::net::TcpStream::connect(address).is_ok());
}

#[test]
fn uncorrelated_error_ids_follow_the_negotiated_version() {
    for version in SUPPORTED_VERSIONS {
        let input = format!(
            "{}\nnot json\n{}\n",
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":version}}),
            json!({"jsonrpc":"2.0","id":null,"method":"ping"})
        );
        let mut output = Vec::new();
        serve(input.as_bytes(), &mut output).unwrap();
        let responses: Vec<Value> = String::from_utf8(output)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(responses[1]["error"]["code"], -32700);
        assert_eq!(responses[2]["error"]["code"], -32600);
        for response in &responses[1..] {
            assert_eq!(response.get("id").is_some(), *version < "2025-11-25");
            if *version < "2025-11-25" {
                assert_eq!(response["id"], Value::Null);
            }
        }
    }
}

#[test]
fn legacy_errors_never_gain_a_result_field() {
    for version in ["2024-11-05", "2025-03-26"] {
        let responses = stdio(&[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":version}}),
            json!({"jsonrpc":"2.0","id":2,"method":"unknown"}),
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"unknown"}}),
        ]);
        for response in &responses[1..] {
            assert!(response.get("error").is_some());
            assert!(response.get("result").is_none());
        }
    }
}

#[test]
fn agent_stops_validate_controls_before_inspecting_or_signalling() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    for flag in ["dry_run", "force"] {
        for invalid in [json!("false"), json!(1), Value::Null] {
            let mut arguments = json!({"agent": std::process::id().to_string()});
            arguments[flag] = invalid;
            let response = call(
                json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stop_agent_ports","arguments":arguments}}),
            );
            assert_eq!(response["result"]["isError"], true);
            assert_eq!(
                response["result"]["content"][0]["text"],
                format!("`arguments.{flag}` must be boolean")
            );
            assert!(std::net::TcpStream::connect(address).is_ok());
        }
    }
    let definition = catalog::definition("stop_agent_ports").unwrap();
    assert_eq!(
        definition["inputSchema"]["properties"]["dry_run"]["default"],
        true
    );
    assert_eq!(definition["annotations"]["destructiveHint"], true);
    assert_eq!(definition["annotations"]["idempotentHint"], false);
}

#[test]
fn agent_stop_schema_accepts_plans_reports_and_empty_results() {
    let schema = &catalog::definition("stop_agent_ports").unwrap()["outputSchema"];
    let plan = holdmap_core::ActionPlan {
        target: ":3000".into(),
        owners: vec![],
        summary: "No owner".into(),
        steps: vec![],
        blocked: None,
        warnings: vec![],
        risk: holdmap_core::Risk::Low,
        allow_protected: false,
    };
    validation::validate(
        &json!({"plans": [plan], "reports": [holdmap_core::StopReport::default()]}),
        schema,
    )
    .unwrap();
    validation::validate(
        &json!({"agents": ["agent:42"], "plans": [], "reports": []}),
        schema,
    )
    .unwrap();
}

#[test]
fn every_agent_kind_is_in_the_output_contract_and_summary() {
    use holdmap_core::agents::AgentKind;
    let schema = &catalog::definition("list_agents").unwrap()["outputSchema"];
    for kind in [
        AgentKind::Cli,
        AgentKind::Ide,
        AgentKind::Desktop,
        AgentKind::Extension,
        AgentKind::Host,
        AgentKind::Tool,
    ] {
        let mut fixture = agents_fixture();
        fixture.agents[0].kind = kind;
        let (text, data) = agents_result(fixture, &json!({}));
        assert!(text.contains(kind.label()));
        validation::validate(&data, schema).unwrap();
    }
}

#[test]
fn oversized_frames_are_rejected_before_dispatch_and_next_frame_is_read() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let destructive = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": "stop_port", "arguments": {"port": address.port()},
            "_meta": {"padding": "x".repeat(MAX_FRAME_BYTES)}
        }
    });
    let input = format!("{destructive}\n{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}}\n");
    let mut output = Vec::new();
    // Tiny buffers make the oversized frame cross many read boundaries.
    serve(
        std::io::BufReader::with_capacity(17, input.as_bytes()),
        &mut output,
    )
    .unwrap();
    let replies: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["error"]["code"], -32600);
    assert!(replies[0].get("id").is_none());
    assert!(replies[0].get("result").is_none());
    assert!(replies[0]["error"]["message"]
        .as_str()
        .unwrap()
        .contains("no requests"));
    assert_eq!(replies[1]["id"], 2);
    assert_eq!(replies[1]["result"], json!({}));
    std::net::TcpStream::connect(address).unwrap();
}

#[test]
fn oversized_legacy_batch_is_rejected_as_a_whole_before_negotiation_changes() {
    let mut requests = vec![json!({
        "jsonrpc": "2.0", "id": 2, "method": "initialize",
        "params": {"protocolVersion": "2025-11-25"}
    })];
    requests.extend((0..MAX_BATCH_MESSAGES).map(|index| {
        json!({
            "jsonrpc": "2.0", "id": index + 3, "method": "ping"
        })
    }));
    let input = format!(
        "{}\n{}\nnot-json\n",
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}),
        Value::Array(requests)
    );
    let mut output = Vec::new();
    serve(input.as_bytes(), &mut output).unwrap();
    let replies: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[1]["error"]["code"], -32600);
    assert_eq!(replies[1].get("id"), Some(&Value::Null));
    assert!(replies[1].get("result").is_none());
    // The first item must not initialize a newer version before the batch is rejected.
    assert_eq!(replies[2]["error"]["code"], -32700);
    assert_eq!(replies[2].get("id"), Some(&Value::Null));
}

#[test]
fn frame_reader_handles_limits_utf8_and_final_frame_without_newline() {
    let at_limit = vec![b' '; MAX_FRAME_BYTES];
    let mut reader = std::io::BufReader::with_capacity(19, at_limit.as_slice());
    assert!(
        matches!(read_frame(&mut reader).unwrap(), Some(Frame::Message(frame)) if frame.len() == MAX_FRAME_BYTES)
    );
    assert!(read_frame(&mut reader).unwrap().is_none());

    let mut input = vec![b'x'; MAX_FRAME_BYTES + 1];
    input.extend_from_slice(b"\n\xff\n{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}");
    let mut output = Vec::new();
    serve(&input[..], &mut output).unwrap();
    let replies: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies[0]["error"]["code"], -32600);
    assert_eq!(replies[1]["error"]["code"], -32700);
    assert_eq!(replies[2]["id"], 3);
    assert_eq!(replies[2]["result"], json!({}));
}

#[test]
fn malformed_wire_controls_preserve_confirmation_and_reinitialize_invalidates_it() {
    use crate::confirmation::{Observation, Request};
    use holdmap_core::{ActionPlan, Owner, ProcRef, Risk, Step};
    let request = Request::Port {
        port: 3000,
        force: false,
        allow_non_dev: false,
    };
    let fixture = Observation {
        request: request.clone(),
        agents: vec![],
        plans: vec![ActionPlan {
            target: ":3000".into(),
            summary: "Synthetic reviewed stop".into(),
            owners: vec![Owner::Process {
                pid: 100,
                name: "node".into(),
            }],
            steps: vec![Step::SignalProcesses {
                processes: vec![ProcRef {
                    pid: 100,
                    name: "node".into(),
                    start_token: 10,
                    command: "node fixture.js".into(),
                }],
                force: false,
                timeout_ms: 5000,
            }],
            blocked: None,
            warnings: vec![],
            risk: Risk::Low,
            allow_protected: false,
        }],
    };
    for invalid in [
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":3000,"dry_run":false}},"dry_run":true}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":3000,"dry_run":false},"force":true}}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":3000,"dry_run":false},"_meta":{"progressToken":false}}}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"stop_port","arguments":{"port":3000,"dry_run":false,"force":"false"}}}),
    ] {
        let mut session = Session::default();
        let id = session.confirmations.issue(fixture.clone()).unwrap();
        let mut invalid = invalid;
        invalid["params"]["arguments"]["confirmation_id"] = json!(id);
        let result = session.handle(invalid).unwrap();
        assert!(result["error"].is_object() || result["result"]["isError"] == true);
        // No live scan or executor is needed: consuming a cached fixture would fail this check.
        assert!(session.confirmations.take(&id, &request).is_ok());
    }
    let mut session = Session::default();
    let id = session.confirmations.issue(fixture).unwrap();
    session.handle(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})).unwrap();
    assert!(session.confirmations.take(&id, &request).is_err());
}

#[test]
fn configured_agents_that_are_not_running_are_listed_and_filtered() {
    let mut report = agents_fixture();
    report
        .configured
        .push(holdmap_core::agents::ConfiguredAgent {
            product: "gemini".into(),
            name: "Gemini CLI".into(),
            capabilities: holdmap_core::agents::AgentCapabilities {
                inspected: true,
                ..Default::default()
            },
        });
    let (text, data) = agents_result(report.clone(), &json!({}));
    assert!(text.contains("Gemini CLI (not running): configured with 0 MCP definitions"));
    assert_eq!(data["configured"][0]["product"], "gemini");
    let (_, other) = agents_result(report, &json!({"agent": "shop-web"}));
    assert!(other.get("configured").is_none());
}

#[test]
fn worktree_tools_reject_malformed_inputs_and_never_return_file_bodies() {
    let listed = call(
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_worktrees","arguments":{}}}),
    );
    assert_eq!(listed["result"]["isError"], false);
    let text = listed["result"]["structuredContent"].to_string();
    assert!(!text.contains("BEGIN "), "{text}");
    assert!(!text.to_ascii_lowercase().contains("api_key"), "{text}");
    for arguments in [
        json!({}),
        json!({"worktree": ""}),
        json!({"worktree": "../etc/passwd"}),
        json!({"worktree": "ok", "count": 0}),
        json!({"worktree": "ok", "near": 0}),
        json!({"worktree": "x".repeat(513)}),
        json!({"worktree": "ok", "extra": true}),
    ] {
        let response = call(
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"suggest_ports_for_worktree","arguments": arguments}}),
        );
        assert_eq!(response["result"]["isError"], true, "{arguments}");
    }
    let extra = call(
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_worktrees","arguments":{"path":"/tmp"}}}),
    );
    assert_eq!(extra["result"]["isError"], true);
}

#[test]
fn discover_and_meta_reject_malformed_protocol_fields() {
    let bad_meta = call(
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"list_worktrees","arguments":{},"_meta":[]}}),
    );
    assert!(bad_meta.get("error").is_some() || bad_meta["result"]["isError"] == true);
    let discovered = call(json!({"jsonrpc":"2.0","id":2,"method":"server/discover","params":{}}));
    assert!(discovered["result"]["supportedVersions"].is_array());
    let dumped = discovered.to_string();
    assert!(!dumped.contains("BEGIN "));
}
