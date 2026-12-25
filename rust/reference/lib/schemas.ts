// Made-up schemas in the ways that PostgreSQL, MySQL, SQLite and SQL Server write them.
export const SCHEMAS: [string, string][] = [
  [
    'pg-library',
    `CREATE TYPE loan_state AS ENUM ('out', 'back', 'lost');
CREATE TABLE library.members (member_id serial PRIMARY KEY, full_name varchar(120) NOT NULL, joined date DEFAULT current_date);
CREATE TABLE library.books (isbn char(13) PRIMARY KEY, title text NOT NULL, pages integer CHECK (pages > 0), shelf text);
CREATE TABLE library.loans (
  id bigserial,
  member_id integer NOT NULL REFERENCES library.members ON DELETE CASCADE,
  isbn char(13) NOT NULL,
  state loan_state NOT NULL DEFAULT 'out',
  due_on timestamptz,
  PRIMARY KEY (id),
  FOREIGN KEY (isbn) REFERENCES library.books (isbn)
);
CREATE UNIQUE INDEX one_open_loan ON library.loans (isbn) WHERE state = 'out';`,
  ],
  [
    'pg-dump',
    `SET statement_timeout = 0;
CREATE EXTENSION IF NOT EXISTS pgcrypto WITH SCHEMA public;
CREATE TYPE public.plan AS ENUM (
    'free',
    'team',
    'company'
);
CREATE TABLE public.accounts (
    id uuid DEFAULT public.gen_random_uuid() NOT NULL,
    plan public.plan DEFAULT 'free'::public.plan NOT NULL,
    created_at timestamp(6) without time zone NOT NULL
);
CREATE TABLE public.projects (
    id uuid NOT NULL,
    account_id uuid NOT NULL,
    name character varying NOT NULL,
    settings jsonb DEFAULT '{}'::jsonb,
    colour text DEFAULT 'blue'::text,
    CONSTRAINT projects_colour_check CHECK ((colour = ANY (ARRAY['blue'::text, 'red'::text, 'green'::text])))
);
ALTER TABLE public.accounts OWNER TO app;
ALTER TABLE ONLY public.accounts ADD CONSTRAINT accounts_pkey PRIMARY KEY (id);
ALTER TABLE ONLY public.projects ADD CONSTRAINT projects_pkey PRIMARY KEY (id);
CREATE INDEX idx_projects_account ON public.projects USING btree (account_id);
ALTER TABLE ONLY public.projects ADD CONSTRAINT fk_account FOREIGN KEY (account_id) REFERENCES public.accounts(id);`,
  ],
  [
    'pg-composite',
    `CREATE TABLE tenants (id int PRIMARY KEY);
CREATE TABLE users (tenant_id int REFERENCES tenants, id int, email text UNIQUE, PRIMARY KEY (tenant_id, id));
CREATE TABLE sessions (token text PRIMARY KEY, tenant_id int, user_id int, FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id));`,
  ],
  [
    'pg-self-and-generated',
    `CREATE TABLE IF NOT EXISTS categories (id int GENERATED ALWAYS AS IDENTITY PRIMARY KEY, parent_id int REFERENCES categories(id), name text NOT NULL, slug text GENERATED ALWAYS AS (lower(name)) STORED);`,
  ],
  [
    'pg-many-values',
    `CREATE TABLE weekdays (id int PRIMARY KEY, day text CHECK (day IN ('mon','tue','wed','thu','fri','sat','sun')), month text CHECK (month IN ('jan','feb','mar','apr','may','jun','jul','aug','sep','oct','nov','dec')));`,
  ],
  [
    'mysql-shop',
    "CREATE TABLE `customers` (\n  `id` bigint unsigned NOT NULL AUTO_INCREMENT,\n  `email` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL,\n  `tier` enum('bronze','silver','gold') DEFAULT 'bronze',\n  PRIMARY KEY (`id`),\n  UNIQUE KEY `uq_email` (`email`)\n) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4;\n# a hash comment\nCREATE TABLE `orders` (\n  `id` bigint unsigned NOT NULL AUTO_INCREMENT,\n  `customer_id` bigint unsigned NOT NULL,\n  `flags` set('gift','rush') DEFAULT NULL,\n  `total` decimal(10,2) unsigned NOT NULL DEFAULT '0.00',\n  PRIMARY KEY (`id`),\n  KEY `idx_customer` (`customer_id`),\n  FULLTEXT KEY `ft` (`flags`),\n  CONSTRAINT `fk_orders_customer` FOREIGN KEY (`customer_id`) REFERENCES `customers` (`id`) ON UPDATE CASCADE\n) ENGINE=InnoDB;",
  ],
  [
    'mysql-alter',
    'CREATE TABLE IF NOT EXISTS a (id int NOT NULL, b_id int, note text);\nCREATE TABLE IF NOT EXISTS b (id int NOT NULL);\nALTER TABLE b ADD PRIMARY KEY (id);\nALTER TABLE a ADD PRIMARY KEY (id), ADD KEY b_idx (b_id);\nALTER TABLE a ADD CONSTRAINT FOREIGN KEY (b_id) REFERENCES b (id);\nALTER TABLE a ADD COLUMN extra varchar(10) NOT NULL, ADD COLUMN IF NOT EXISTS more int REFERENCES b;\nALTER TABLE missing ADD COLUMN x int;\nALTER TABLE a DROP COLUMN note;',
  ],
  [
    'mysql-key-column',
    'CREATE TABLE settings (`key` varchar(64) NOT NULL, value text, index int, PRIMARY KEY (`key`), INDEX (value(20)));',
  ],
  [
    'sqlite-blog',
    `PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS author(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE IF NOT EXISTS post(id INTEGER PRIMARY KEY, author INTEGER NOT NULL REFERENCES author(id), title TEXT, body BLOB, draft BOOLEAN DEFAULT 1 CHECK (draft IN (0, 1)));
CREATE TABLE comment(id INTEGER PRIMARY KEY, post INTEGER REFERENCES post, reply_to INTEGER REFERENCES comment(id), body);
CREATE TABLE tag(name TEXT PRIMARY KEY) WITHOUT ROWID;
CREATE TABLE post_tag(post INTEGER REFERENCES post ON DELETE CASCADE, tag TEXT REFERENCES tag, PRIMARY KEY(post, tag));`,
  ],
  [
    'sqlite-temp-and-virtual',
    `CREATE TEMP TABLE scratch (a, b);
CREATE VIRTUAL TABLE docs USING fts5(title, body);
CREATE TABLE "weird name" ("col one" text, "col""two" int);
CREATE TABLE other (x int REFERENCES "weird name"("col one"));`,
  ],
  [
    'mssql-hr',
    `USE [hr]
GO
SET ANSI_NULLS ON
GO
CREATE TABLE [dbo].[Department]([DeptId] [int] IDENTITY(1,1) NOT NULL, [Title] [nvarchar](100) NOT NULL,
 CONSTRAINT [PK_Department] PRIMARY KEY CLUSTERED ([DeptId] ASC)) ON [PRIMARY]
GO
CREATE TABLE [dbo].[Employee]([EmpId] [uniqueidentifier] ROWGUIDCOL NOT NULL DEFAULT (newid()), [DeptId] [int] NULL, [ManagerId] [uniqueidentifier] NULL, [Salary] [money] SPARSE NULL, PRIMARY KEY ([EmpId]))
GO
ALTER TABLE [dbo].[Employee] WITH CHECK ADD FOREIGN KEY([DeptId]) REFERENCES [dbo].[Department] ([DeptId])
GO
ALTER TABLE [dbo].[Employee] ADD CONSTRAINT [FK_Manager] FOREIGN KEY ([ManagerId]) REFERENCES [dbo].[Employee] ([EmpId])
GO`,
  ],
  [
    'mssql-no-separators',
    `CREATE TABLE Vehicle (Vin char(17) NOT NULL PRIMARY KEY, Kind nvarchar(10) CHECK (Kind IN (N'car', N'van')))
CREATE TABLE Trip (Id int PRIMARY KEY, Vin char(17) NOT NULL REFERENCES Vehicle, Km decimal(8, 1))
CREATE NONCLUSTERED INDEX ix_trip ON Trip (Vin)
ALTER TABLE Trip ADD Note nvarchar(max) NULL`,
  ],
  [
    'upper-lower-names',
    'create table Parent (ID int primary key); create table child (id int primary key, parent int references PARENT(id), Parent_2 int references parent);',
  ],
  [
    'key-to-nothing',
    'CREATE TABLE a (id int, other_id int REFERENCES other(id), FOREIGN KEY (missing) REFERENCES a(id));',
  ],
  [
    'one-to-one',
    'CREATE TABLE person (id int PRIMARY KEY); CREATE TABLE passport (person_id int PRIMARY KEY REFERENCES person, number text UNIQUE);',
  ],
  ['empty-table', 'CREATE TABLE nothing (); CREATE TABLE something (id int);'],
  ['block-comments', '/* ; CREATE TABLE no (a int); */ CREATE TABLE yes (a int /* , b int */, -- c int,\n d int);'],
  ['unicode', "CREATE TABLE café (id int PRIMARY KEY, größe text CHECK (größe IN ('klein', 'groß')), 名前 text);"],
  [
    'exclude-like',
    'CREATE TABLE base (id int); CREATE TABLE copy (LIKE base INCLUDING ALL, extra int, EXCLUDE USING gist (extra WITH =), period tstzrange, text text);',
  ],
  [
    'wide',
    'CREATE TABLE facts (id bigint PRIMARY KEY, ' +
      Array.from({ length: 40 }, (_, i) => `metric_${i} double precision`).join(', ') +
      ');',
  ],
  [
    'star',
    Array.from({ length: 8 }, (_, i) => `CREATE TABLE dim_${i} (id int PRIMARY KEY, label text);`).join('\n') +
      '\nCREATE TABLE fact (id int PRIMARY KEY, ' +
      Array.from({ length: 8 }, (_, i) => `d${i} int NOT NULL REFERENCES dim_${i}`).join(', ') +
      ');',
  ],
  [
    'long-chain',
    'CREATE TABLE t0 (id int PRIMARY KEY);' +
      Array.from(
        { length: 11 },
        (_, i) => `CREATE TABLE t${i + 1} (id int PRIMARY KEY, prev int REFERENCES t${i});`,
      ).join(''),
  ],
  ['truncated', 'CREATE TABLE a (id int, b varchar('],
  ['not-a-schema', 'SELECT * FROM a; DROP TABLE b;'],
  ['nothing', ''],
];
