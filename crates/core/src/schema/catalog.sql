-- One row per column of every user relation, plus one for each empty schema or relation.
SELECT
    n.nspname::text AS "schema",
    array_position(current_schemas(false), n.nspname) AS "search_rank",
    c.relname::text AS "relation",
    c.relkind::text AS "kind",
    a.attname::text AS "column",
    pg_catalog.format_type(a.atttypid, a.atttypmod) AS "data_type",
    NOT a.attnotnull AS "nullable",
    COALESCE(a.attnum = ANY (pk.indkey::int2[]), false) AS "primary_key"
FROM pg_catalog.pg_namespace n
LEFT JOIN pg_catalog.pg_class c
    ON c.relnamespace = n.oid AND c.relkind IN ('r', 'p', 'f', 'v', 'm')
LEFT JOIN pg_catalog.pg_attribute a
    ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
LEFT JOIN pg_catalog.pg_index pk
    ON pk.indrelid = c.oid AND pk.indisprimary
WHERE n.nspname !~ '^pg_' AND n.nspname <> 'information_schema'
ORDER BY n.nspname, c.relname, a.attnum
