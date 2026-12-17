import type { ForeignKey, Relation, Schema } from '@/shared/api/bindings';
import { quoteName } from './vocabulary';

/** A relation along with where it lives and the foreign keys pointing to it. */
export interface CatalogRelation {
  schema: string;
  relation: Relation;
  referencedBy: { from: CatalogRelation; key: ForeignKey }[];
}

/** The loaded structure, indexed for lookups by name. */
export class Catalog {
  readonly relations: CatalogRelation[] = [];
  readonly schemaNames: string[];
  private readonly bySchema = new Map<string, Map<string, CatalogRelation>>();
  private readonly searchPath: string[];

  constructor(schemas: Schema[]) {
    this.schemaNames = schemas.map((schema) => schema.name);
    this.searchPath = schemas
      .filter((schema) => schema.searchRank != null)
      .sort((a, b) => a.searchRank! - b.searchRank!)
      .map((schema) => schema.name);
    for (const schema of schemas) {
      const entries = schema.relations.map((relation) => ({ schema: schema.name, relation, referencedBy: [] }));
      this.relations.push(...entries);
      this.bySchema.set(schema.name, new Map(entries.map((entry) => [entry.relation.name, entry])));
    }
    for (const from of this.relations) {
      for (const key of from.relation.foreignKeys) this.target(key)?.referencedBy.push({ from, key });
    }
  }

  /** Finds `[relation]` through the search path, or `[schema, relation]`. */
  resolve(path: string[]): CatalogRelation | undefined {
    const name = path.at(-1) ?? '';
    const schemas = path.length > 1 ? path.slice(-2, -1) : this.searchPath;
    return schemas.map((schema) => this.bySchema.get(schema)?.get(name)).find(Boolean);
  }

  target(key: ForeignKey): CatalogRelation | undefined {
    return this.resolve([key.targetSchema, key.targetRelation]);
  }

  inSearchPath(entry: CatalogRelation): boolean {
    return this.resolve([entry.relation.name]) === entry;
  }

  /** The shortest way to write this relation in a query. */
  reference(entry: CatalogRelation): string {
    const name = quoteName(entry.relation.name);
    return this.inSearchPath(entry) ? name : `${quoteName(entry.schema)}.${name}`;
  }
}
