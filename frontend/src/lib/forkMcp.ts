// FORK: F13 - the bundled MCP server that lets AI tools read my meetings.
// These interfaces mirror `McpInfo` and `McpTest` in
// src-tauri/src/fork/mcp/mod.rs by hand: keep the field names identical.
import { invoke } from '@tauri-apps/api/core';

export interface ForkMcpInfo {
  /** The server binary was found. */
  available: boolean;
  /** Why it is not available, in plain English; null when it is. */
  message: string | null;
  /** Full path of the server binary. */
  command: string;
  args: string[];
  /** `notewright`, or `notewright-dev` for Notewright Dev. */
  server_name: string;
  /** `{"mcpServers": {...}}` for Claude Desktop's configuration file. */
  claude_desktop_json: string;
  /** One line to run in Terminal. */
  claude_code_command: string;
  /** The meetings folder the server reads (Settings → Storage & Export). */
  meetings_folder: string;
}

export interface ForkMcpTest {
  ok: boolean;
  /** Meetings the server can see, when the test got that far. */
  meetings: number | null;
  /** "Working – 5 tools, 142 meetings." or a plain reason. */
  message: string;
}

export const forkMcpInfo = () => invoke<ForkMcpInfo>('fork_mcp_info');

/** Starts the server, asks it for its tools and meetings, and stops it (at most 10 seconds). */
export const forkMcpTest = () => invoke<ForkMcpTest>('fork_mcp_test');
