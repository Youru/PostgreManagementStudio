-- One row per foreign key. Copies made by PostgreSQL for partitions are left out.
SELECT
    n.nspname::text AS "schema",
    c.relname::text AS "relation",
    rn.nspname::text AS "target_schema",
    rc.relname::text AS "target_relation",
    (
        SELECT array_agg(a.attname::text ORDER BY k.position)
        FROM unnest(fk.conkey) WITH ORDINALITY AS k (attnum, position)
        JOIN pg_catalog.pg_attribute a ON a.attrelid = fk.conrelid AND a.attnum = k.attnum
    ) AS "columns",
    (
        SELECT array_agg(a.attname::text ORDER BY k.position)
        FROM unnest(fk.confkey) WITH ORDINALITY AS k (attnum, position)
        JOIN pg_catalog.pg_attribute a ON a.attrelid = fk.confrelid AND a.attnum = k.attnum
    ) AS "target_columns"
FROM pg_catalog.pg_constraint fk
JOIN pg_catalog.pg_class c ON c.oid = fk.conrelid
JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
JOIN pg_catalog.pg_class rc ON rc.oid = fk.confrelid
JOIN pg_catalog.pg_namespace rn ON rn.oid = rc.relnamespace
WHERE fk.contype = 'f' AND fk.conparentid = 0
ORDER BY n.nspname, c.relname, fk.conname
