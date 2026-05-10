mod api_key;
mod lock;
mod oauth;
mod prompt;

#[cfg(test)]
#[allow(non_snake_case)]
mod tests;

pub use api_key::{ApiKeySource, ResolvedKey, has_claude_cli_oauth_only, resolve_api_key};
pub use lock::LockError;
pub use oauth::{
    LoadError, OauthCredentials, SaveError, credentials_path, load_oauth_credentials,
    save_oauth_credentials,
};
pub use prompt::{
    default_env_var, is_optional_key_provider, key_format_hint, key_url, print_missing_key_error,
    prompt_api_key, prompt_save_to_config, validate_api_key,
};
