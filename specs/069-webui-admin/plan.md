# Plan: Dedicated admin

- `crates/sesh-cli/src/setup.rs`: no admin email or name for the first
  person; closing lines name who still needs an account.
- `crates/sesh-cli/src/user.rs`: `checked_email` refuses the admin's email.
- `crates/sesh-cli/src/webui.rs`: `Account.role` from the account list.
- `crates/sesh-cli/src/doctor/links.rs`: `admin_check` (`webui-admin`),
  run whenever there are people.
