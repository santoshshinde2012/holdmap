import { describe, expect, it } from "vitest";
import { osvPackages } from "./analyzers-demo";
import { mockAgents } from "./mock-agents";
import type { AgentsReport } from "./types";

function withServers(report: AgentsReport, servers: NonNullable<AgentsReport["agents"][number]["capabilities"]>["mcp_servers"]): AgentsReport {
  return {
    ...report,
    agents: report.agents.map((a) => ({ ...a, capabilities: a.capabilities ? { ...a.capabilities, mcp_servers: a.product === "cursor" ? servers : [] } : a.capabilities })),
    configured: report.configured?.map((a) => ({ ...a, capabilities: { ...a.capabilities, mcp_servers: [] } })),
  };
}

describe("demo OSV packages", () => {
  it("counts a pinned npm package, a pinned uvx package, and skips an unpinned one", () => {
    const report = withServers(mockAgents(undefined, true), [
      { id: "npm", name: "files", scope: "project", source_path: "/tmp/mcp.json", project_path: null, transport: "stdio", enabled: true, evidence: "observed", launch: { runner: "npx", package: "@modelcontextprotocol/server-filesystem@2025.8.21", pinned: true }, env_names: [], header_names: [], runtime: { state: "not_seen", pids: [] } },
      { id: "pypi", name: "time", scope: "project", source_path: "/tmp/mcp.json", project_path: null, transport: "stdio", enabled: true, evidence: "observed", launch: { runner: "uvx", package: "mcp-server-time==1.2.3", pinned: true }, env_names: [], header_names: [], runtime: { state: "not_seen", pids: [] } },
      { id: "loose", name: "github", scope: "user", source_path: "/tmp/mcp.json", project_path: null, transport: "stdio", enabled: true, evidence: "observed", launch: { runner: "npx", package: "@modelcontextprotocol/server-github", pinned: false }, env_names: [], header_names: [], runtime: { state: "not_seen", pids: [] } },
    ]);
    expect(osvPackages(report)).toEqual([
      { ecosystem: "npm", name: "@modelcontextprotocol/server-filesystem", version: "2025.8.21", agents: ["cursor"] },
      { ecosystem: "PyPI", name: "mcp-server-time", version: "1.2.3", agents: ["cursor"] },
    ]);
  });
});
