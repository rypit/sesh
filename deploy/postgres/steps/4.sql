-- Schema 4 (specs/022, ADR 0029): schedules. `gateway.sql`, which `sesh up`
-- runs after the steps, makes the tables (`schedules`, `tasks`,
-- `main_chats`, `notify_settings`, `notify_queue`, `notify_counts`,
-- `page_grants`); this step marks the version, so `sesh up` backs up first
-- and an older gateway image is refused.
SELECT 1;
