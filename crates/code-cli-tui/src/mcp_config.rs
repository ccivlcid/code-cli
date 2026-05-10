use code_cli_core::config::McpServerConfig;

pub(crate) fn custom_server_config(
    command_line: &str,
    cwd: &str,
) -> Result<McpServerConfig, String> {
    let tokens = split_command_line(command_line)?;
    let Some((command, args)) = tokens.split_first() else {
        return Err("command is required.".to_string());
    };
    if command.trim().is_empty() {
        return Err("command is required.".to_string());
    }
    Ok(McpServerConfig {
        command: command.clone(),
        args: args.to_vec(),
        cwd: Some(cwd.to_string()),
        auto_restart: true,
        ..Default::default()
    })
}

pub(crate) fn split_command_line(input: &str) -> Result<Vec<String>, String> {
    let mut parser = ArgParser::new(input);
    parser.parse()
}

pub(crate) fn validate_server_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("MCP server name is required.".to_string());
    }
    if name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        Ok(())
    } else {
        Err("MCP server name may contain only letters, numbers, '-' and '_'.".to_string())
    }
}

struct ArgParser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    quote: Option<char>,
    tokens: Vec<String>,
    current: String,
}

impl<'a> ArgParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            chars: input.chars().peekable(),
            quote: None,
            tokens: Vec::new(),
            current: String::new(),
        }
    }

    fn parse(&mut self) -> Result<Vec<String>, String> {
        while let Some(ch) = self.chars.next() {
            self.push_char(ch);
        }
        if self.quote.is_some() {
            return Err("unterminated quote in MCP command".to_string());
        }
        self.push_token();
        Ok(std::mem::take(&mut self.tokens))
    }

    fn push_char(&mut self, ch: char) {
        if ch == '\\' && self.push_escaped_char() {
            return;
        }
        match self.quote {
            Some(q) if ch == q => self.quote = None,
            Some(_) => self.current.push(ch),
            None if ch == '"' || ch == '\'' => self.quote = Some(ch),
            None if ch.is_whitespace() => self.push_token(),
            None => self.current.push(ch),
        }
    }

    fn push_escaped_char(&mut self) -> bool {
        let Some(next) = self.chars.peek().copied() else {
            self.current.push('\\');
            return true;
        };
        if matches!(next, '"' | '\'' | '\\') {
            self.current.push(next);
            let _ = self.chars.next();
        } else {
            self.current.push('\\');
        }
        true
    }

    fn push_token(&mut self) {
        if !self.current.is_empty() {
            self.tokens.push(std::mem::take(&mut self.current));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_command_line_keeps_quoted_windows_paths() {
        let tokens = split_command_line(r#"npx.cmd -y pkg "C:\My Repo" 'C:/other repo'"#)
            .expect("valid command");

        assert_eq!(tokens[0], "npx.cmd");
        assert_eq!(tokens[3], r"C:\My Repo");
        assert_eq!(tokens[4], "C:/other repo");
    }

    #[test]
    fn validates_server_names_for_toml_keys() {
        assert!(validate_server_name("github-tools").is_ok());
        assert!(validate_server_name("github.tools").is_err());
    }

    #[test]
    fn custom_config_splits_command_and_args() {
        let config = custom_server_config("npx.cmd -y @pkg/server C:/repo", "C:/repo")
            .expect("valid config");

        assert_eq!(config.command, "npx.cmd");
        assert_eq!(config.args, ["-y", "@pkg/server", "C:/repo"]);
        assert_eq!(config.cwd.as_deref(), Some("C:/repo"));
        assert!(config.auto_restart);
    }
}
