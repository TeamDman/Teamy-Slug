mod app_home;
mod cache;

pub use app_home::*;
pub use cache::*;

pub const APP_HOME_ENV_VAR: &str = "TEAMY_SLUG_HOME_DIR";
pub const TEAMY_SLUG_HOME_DIR_NAME: &str = "teamy-slug";

pub const APP_CACHE_ENV_VAR: &str = "TEAMY_SLUG_CACHE_DIR";
pub const TEAMY_SLUG_CACHE_DIR_NAME: &str = "teamy-slug";
