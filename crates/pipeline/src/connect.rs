//! How to connect Claude Desktop or Claude Code to this library through `mcp-server`, so an
//! agent can translate with its own model (`save_translations`) and the user needs no API
//! key in PaperZ.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Serialize;

/// The server name the snippets register.
pub const SERVER_NAME: &str = "paperz";

/// What the Settings screen shows to connect an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AgentConnection {
    /// The `mcp-server` program, if the app has it (the installed app does; a development
    /// build only after `cargo build -p mcp-server`).
    pub mcp_server: Option<String>,
    /// The library the agent works on: the app's own.
    pub data_dir: String,
    /// The `mcpServers` entry for Claude Desktop's `claude_desktop_config.json`.
    pub desktop_config: Option<String>,
    /// The command that adds the server to Claude Code.
    pub code_command: Option<String>,
}

/// `mcp-server` next to `exe` (the app's own program), as the installer puts it.
pub fn mcp_server_beside(exe: &Path) -> Option<PathBuf> {
    let program = exe
        .parent()?
        .join(format!("mcp-server{}", std::env::consts::EXE_SUFFIX));
    program.is_file().then_some(program)
}

/// The snippets for `mcp_server` (if any) on the library at `data_dir`.
pub fn agent_connection(mcp_server: Option<&Path>, data_dir: &Path) -> AgentConnection {
    let data = data_dir.display().to_string();
    let Some(server) = mcp_server else {
        return AgentConnection {
            mcp_server: None,
            data_dir: data,
            desktop_config: None,
            code_command: None,
        };
    };
    let program = server.display().to_string();
    let entry = serde_json::json!({
        "mcpServers": {
            SERVER_NAME: { "command": program, "args": ["--data-dir", data] }
        }
    });
    let desktop_config = serde_json::to_string_pretty(&entry).ok();
    let code_command = format!(
        "claude mcp add {SERVER_NAME} -- {} --data-dir {}",
        quoted(&program),
        quoted(&data)
    );
    AgentConnection {
        mcp_server: Some(program),
        data_dir: data,
        desktop_config,
        code_command: Some(code_command),
    }
}

/// `text` in double quotes for a shell, if it needs them.
fn quoted(text: &str) -> String {
    if text.is_empty() || text.contains([' ', '"', '\'', '&', '(', ')', ';']) {
        format!("\"{}\"", text.replace('"', "\\\""))
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_server_there_is_nothing_to_copy() {
        let c = agent_connection(None, Path::new("lib"));
        assert_eq!(c.mcp_server, None);
        assert_eq!(c.desktop_config, None);
        assert_eq!(c.code_command, None);
        assert_eq!(c.data_dir, "lib");
    }

    #[test]
    fn snippets_name_the_server_and_the_library() {
        let server = Path::new("C:/Program Files/PaperZ/mcp-server.exe");
        let c = agent_connection(Some(server), Path::new("C:/Users/a/AppData/Roaming/app"));
        let config: serde_json::Value =
            serde_json::from_str(c.desktop_config.as_deref().unwrap_or_default())
                .unwrap_or_else(|e| panic!("{e}"));
        let entry = &config["mcpServers"]["paperz"];
        assert_eq!(entry["command"], "C:/Program Files/PaperZ/mcp-server.exe");
        assert_eq!(
            entry["args"],
            serde_json::json!(["--data-dir", "C:/Users/a/AppData/Roaming/app"])
        );
        assert_eq!(
            c.code_command.as_deref(),
            Some(
                "claude mcp add paperz -- \"C:/Program Files/PaperZ/mcp-server.exe\" \
                 --data-dir C:/Users/a/AppData/Roaming/app"
            )
        );
    }
}
