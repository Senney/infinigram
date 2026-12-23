import { expect, test } from 'vitest';
import { parseSql } from '../src/sql';

const keys = (sql: string) => parseSql(sql).keys.map((k) => `${k.from}.${k.column}>${k.to}.${k.target}`);

test('PostgreSQL dump: keys added later, enums, quoted and schema-qualified names', () => {
  const sql = `
    -- a comment; with a semicolon
    CREATE TYPE public.order_status AS ENUM ('new', 'paid', 'can''t ship');
    CREATE TABLE public.customers (id uuid DEFAULT gen_random_uuid() NOT NULL, email character varying(255) NOT NULL, created timestamp with time zone DEFAULT now());
    CREATE TABLE IF NOT EXISTS "public"."Orders" (
      id bigint NOT NULL, customer_id uuid, status public.order_status DEFAULT 'new'::public.order_status NOT NULL,
      total numeric(12, 2) CHECK (total >= 0), tags text[],
      CONSTRAINT kind_check CHECK ((kind)::text = ANY (ARRAY['web'::text, 'shop'::text])), kind text
    );
    CREATE FUNCTION f() RETURNS trigger AS $$ BEGIN CREATE TABLE nope (a int); END; $$ LANGUAGE plpgsql;
    ALTER TABLE ONLY public.customers ADD CONSTRAINT customers_pkey PRIMARY KEY (id);
    ALTER TABLE ONLY public."Orders" ADD CONSTRAINT fk FOREIGN KEY (customer_id) REFERENCES public.customers(id) ON DELETE CASCADE;`;
  const { tables } = parseSql(sql);
  expect(tables.map((t) => t.name)).toEqual(['customers', 'Orders']);
  const col = (t: number, n: string) => tables[t].columns.find((c) => c.name === n)!;
  expect(col(0, 'id')).toMatchObject({ type: 'uuid', pk: true, required: true });
  expect(col(0, 'email').type).toBe('character varying(255)');
  expect(col(0, 'created').type).toBe('timestamp with time zone');
  expect(col(1, 'status')).toMatchObject({ values: ['new', 'paid', "can't ship"], required: true });
  expect(col(1, 'total').type).toBe('numeric(12,2)');
  expect(col(1, 'tags').type).toBe('text[]');
  expect(col(1, 'kind').values).toEqual(['web', 'shop']);
  expect(keys(sql)).toEqual(['Orders.customer_id>customers.id']);
});

test('MySQL: backticks, inline enum, indexes, table options', () => {
  const sql =
    "CREATE TABLE `users` (`id` int(11) unsigned NOT NULL AUTO_INCREMENT COMMENT 'the id, really', `role` enum('admin','member') NOT NULL, `key` varchar(20), PRIMARY KEY (`id`), UNIQUE KEY `u` (`key`), KEY `r` (`role`)) ENGINE=InnoDB;\nCREATE TABLE posts (id int PRIMARY KEY, user_id int NOT NULL, KEY user_idx (user_id), CONSTRAINT `p1` FOREIGN KEY (`user_id`) REFERENCES `users` (`id`));";
  const { tables } = parseSql(sql);
  expect(tables[0].columns.map((c) => c.name)).toEqual(['id', 'role', 'key']);
  expect(tables[0].columns[0]).toMatchObject({ type: 'int(11) unsigned', pk: true });
  expect(tables[0].columns[1].values).toEqual(['admin', 'member']);
  expect(tables[1].columns.map((c) => c.name)).toEqual(['id', 'user_id']);
  expect(keys(sql)).toEqual(['posts.user_id>users.id']);
});

test('SQLite: columns without types, inline references without a column, self reference', () => {
  const sql =
    "CREATE TABLE a (id INTEGER PRIMARY KEY AUTOINCREMENT, name, parent INTEGER REFERENCES a, kind TEXT CHECK (kind IN ('x', 'y')));create table b (a_id integer not null unique references a on delete cascade, key text, primary key (a_id, key)) without rowid;";
  const { tables } = parseSql(sql);
  expect(tables[0].columns.map((c) => [c.name, c.type])).toEqual([
    ['id', 'integer'],
    ['name', ''],
    ['parent', 'integer'],
    ['kind', 'text'],
  ]);
  expect(tables[0].columns[3].values).toEqual(['x', 'y']);
  expect(tables[1].columns.map((c) => c.pk)).toEqual([true, true]);
  expect(keys(sql)).toEqual(['a.parent>a.id', 'b.a_id>a.id']);
});

test('SQL Server: brackets, GO, no semicolons', () => {
  const sql = `CREATE TABLE [dbo].[Team] ([Id] INT IDENTITY(1,1) NOT NULL, [Name] NVARCHAR(MAX) NULL, CONSTRAINT [PK_Team] PRIMARY KEY CLUSTERED ([Id] ASC))
GO
CREATE TABLE [dbo].[Player] ([Id] INT NOT NULL PRIMARY KEY, [Team Id] INT NULL)
GO
ALTER TABLE [dbo].[Player] WITH CHECK ADD CONSTRAINT [FK_P] FOREIGN KEY([Team Id]) REFERENCES [dbo].[Team] ([Id])
GO`;
  const { tables } = parseSql(sql);
  expect(tables.map((t) => t.columns.map((c) => c.name))).toEqual([
    ['Id', 'Name'],
    ['Id', 'Team Id'],
  ]);
  expect(tables[0].columns[0].pk).toBe(true);
  expect(keys(sql)).toEqual(['Player.Team Id>Team.Id']);
});

test('text that is not a schema gives nothing, and broken SQL does not hang', () => {
  expect(parseSql('hello there').tables).toEqual([]);
  expect(parseSql('SELECT * FROM a; DROP TABLE b;').tables).toEqual([]);
  expect(parseSql('CREATE TABLE a (id int, b varchar(').tables[0].columns.length).toBeGreaterThan(0);
  expect(parseSql('CREATE TABLE a AS SELECT 1').tables).toEqual([]);
});
