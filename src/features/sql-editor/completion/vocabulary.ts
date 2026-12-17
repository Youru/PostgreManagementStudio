const words = (text: string) => text.trim().split(/\s+/);
const phrases = (text: string) => text.split(',').map((phrase) => phrase.trim().replace(/\s+/g, ' '));

/** Words PostgreSQL refuses as a bare name: they need quotes, and cannot be an alias. */
export const RESERVED: ReadonlySet<string> = new Set(
  words(`
    all analyse analyze and any array as asc asymmetric authorization binary both case cast check collate
    collation column concurrently constraint create cross current_catalog current_date current_role
    current_schema current_time current_timestamp current_user default deferrable desc distinct do else end
    except false fetch for foreign freeze from full grant group having ilike in initially inner intersect into
    is isnull join lateral leading left like limit localtime localtimestamp natural not notnull null offset on
    only or order outer overlaps placing primary references returning right select session_user similar some
    symmetric system_user table tablesample then to trailing true union unique user using variadic verbose when
    where window with
  `),
);

/** Valid names that, right after a table, continue the statement rather than name an alias. */
export const NOT_AN_ALIAS: ReadonlySet<string> = new Set([
  ...RESERVED,
  ...words('set values insert update delete merge begin commit rollback alter drop overriding'),
]);

export const STATEMENT_KEYWORDS = phrases(`
  SELECT, INSERT INTO, UPDATE, DELETE FROM, WITH, VALUES, CREATE TABLE, CREATE VIEW, CREATE INDEX, ALTER TABLE,
  DROP TABLE, DROP VIEW, TRUNCATE, EXPLAIN, EXPLAIN ANALYZE, BEGIN, COMMIT, ROLLBACK, MERGE INTO
`);

export const CLAUSE_KEYWORDS = phrases(`
  FROM, WHERE, JOIN, LEFT JOIN, RIGHT JOIN, INNER JOIN, FULL JOIN, CROSS JOIN, LATERAL, ON, USING, GROUP BY,
  HAVING, ORDER BY, LIMIT, OFFSET, UNION, UNION ALL, INTERSECT, EXCEPT, SET, VALUES, SELECT, RETURNING,
  ON CONFLICT, DO NOTHING, DO UPDATE SET, FOR UPDATE, WINDOW, AS
`);

export const EXPRESSION_KEYWORDS = phrases(`
  AND, OR, NOT, IN, IS NULL, IS NOT NULL, IS DISTINCT FROM, LIKE, ILIKE, BETWEEN, EXISTS, ANY, ALL, CASE, WHEN,
  THEN, ELSE, END, DISTINCT, NULL, TRUE, FALSE, DEFAULT, ASC, DESC, NULLS FIRST, NULLS LAST, OVER,
  PARTITION BY, FILTER, INTERVAL, CURRENT_DATE, CURRENT_TIMESTAMP
`);

export const FUNCTIONS = words(`
  abs age array_agg array_length avg bool_and bool_or btrim cardinality ceil char_length coalesce concat
  concat_ws count date_bin date_part date_trunc dense_rank extract first_value floor format gen_random_uuid
  generate_series greatest initcap json_agg json_build_object jsonb_agg jsonb_array_elements
  jsonb_build_object jsonb_each jsonb_object_keys jsonb_set lag last_value lead least left length lower lpad
  ltrim make_date max md5 min mod now ntile nullif percentile_cont position power random rank regexp_match
  regexp_replace repeat replace reverse right round row_number rpad rtrim split_part sqrt string_agg
  string_to_array substring sum to_char to_date to_json to_jsonb to_number to_timestamp trim trunc unnest upper
`);

export const TYPES = phrases(`
  bigint, boolean, bytea, char, date, double precision, inet, integer, interval, json, jsonb, numeric, real,
  regclass, smallint, text, time, timestamp, timestamptz, uuid, varchar
`);

/** Writes a name so that PostgreSQL reads it back unchanged. */
export function quoteName(name: string): string {
  return /^[a-z_][a-z0-9_$]*$/.test(name) && !RESERVED.has(name) ? name : `"${name.replaceAll('"', '""')}"`;
}
