-- !UP
create table projects (
  id integer primary key autoincrement,
  name text not null unique,
  created_at text not null default (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

create table todos (
  id integer primary key autoincrement,
  project_id integer not null references projects (id) on delete cascade,
  title text not null,
  status text not null default 'pending'
    check (status in ('pending', 'in_progress', 'done')),
  priority integer not null default 3,
  tags text not null default '[]',
  metadata text,
  created_at text not null default (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  updated_at text not null default (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  unique (project_id, title)
);

create index todos_project_status_idx on todos (project_id, status);

-- !DOWN
drop index if exists todos_project_status_idx;

drop table if exists todos;

drop table if exists projects;
