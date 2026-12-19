use zed_extension_api::{self as zed, settings::LspSettings, LanguageServerId, Result};

const LANGUAGE_SERVER_ID: &str = "bsc-lsp";
const EXECUTABLE_NAME: &str = "bsc-lsp";

struct BackslashExtension;

impl BackslashExtension {
    fn resolve_command(
        &self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let server_name = language_server_id.as_ref();
        let settings = LspSettings::for_worktree(server_name, worktree).ok();
        let binary = settings
            .as_ref()
            .and_then(|settings| settings.binary.as_ref());
        let configured_path = binary
            .and_then(|binary| binary.path.clone())
            .filter(|path| !path.trim().is_empty());
        let arguments = binary
            .and_then(|binary| binary.arguments.clone())
            .unwrap_or_default();
        let environment = binary
            .and_then(|binary| binary.env.as_ref())
            .map(|env| {
                env.iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect()
            })
            .unwrap_or_default();

        let command = if let Some(path) = configured_path {
            path
        } else {
            self.discover_binary(worktree)?
        };

        Ok(zed::Command {
            command,
            args: arguments,
            env: environment,
        })
    }

    fn discover_binary(&self, worktree: &zed::Worktree) -> Result<String> {
        if let Some(path) = worktree.which(EXECUTABLE_NAME) {
            return Ok(path);
        }
        if let Some(bsc_path) = worktree.which("bsc") {
            return Ok(sibling_executable(&bsc_path, EXECUTABLE_NAME));
        }
        Err(format!(
            "`{EXECUTABLE_NAME}` was not found on PATH; build `bsc-lsp` or set `lsp.{LANGUAGE_SERVER_ID}.binary.path` in your Zed settings"
        ))
    }
}

impl zed::Extension for BackslashExtension {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        self.resolve_command(language_server_id, worktree)
    }
}

fn sibling_executable(executable: &str, name: &str) -> String {
    let separator = executable.rfind(['/', '\\']);
    let suffix = match zed::current_platform().0 {
        zed::Os::Windows => ".exe",
        zed::Os::Mac | zed::Os::Linux => "",
    };
    match separator {
        Some(index) => format!("{}{name}{suffix}", &executable[..=index]),
        None => format!("{name}{suffix}"),
    }
}

zed::register_extension!(BackslashExtension);
