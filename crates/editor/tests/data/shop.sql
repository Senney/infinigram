-- A small shop, used by the tests.
CREATE TABLE customers (id uuid PRIMARY KEY, email text NOT NULL UNIQUE, name text);
CREATE TABLE addresses (id uuid PRIMARY KEY, customer_id uuid NOT NULL REFERENCES customers(id), street text, city text, postcode text);
CREATE TABLE products (sku text PRIMARY KEY, title text NOT NULL, price numeric(12, 2) NOT NULL);
CREATE TABLE orders (
  id uuid PRIMARY KEY,
  customer_id uuid NOT NULL REFERENCES customers(id),
  ship_to uuid REFERENCES addresses(id),
  status text NOT NULL CHECK (status IN ('new', 'paid', 'shipped', 'returned')),
  placed_at timestamp with time zone DEFAULT now()
);
CREATE TABLE order_lines (order_id uuid NOT NULL REFERENCES orders(id), sku text NOT NULL REFERENCES products(sku), qty int NOT NULL, PRIMARY KEY (order_id, sku));
CREATE TABLE payments (id uuid PRIMARY KEY, order_id uuid NOT NULL UNIQUE REFERENCES orders(id), amount numeric(12, 2));
CREATE TABLE stock (id int PRIMARY KEY, sku text NOT NULL REFERENCES products(sku), on_hand int);
