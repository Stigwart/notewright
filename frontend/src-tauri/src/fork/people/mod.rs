//! FORK: RD-2 - the people I work with, saved in `fork_people`. Filled from
//! the calendar attendees of recorded meetings; an action's owner can point
//! at one (RD-3). Names and emails are private: never logged.

pub mod commands;
pub mod resolve;
pub mod service;
pub mod store;

/// The email addresses of my connected calendar accounts: I am never a person.
pub fn my_accounts<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Vec<String> {
    crate::fork::calendar::service::accounts(app)
        .into_iter()
        .map(|account| account.email)
        .collect()
}
