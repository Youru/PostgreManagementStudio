import { Catalog } from './completion/catalog';
import { complete, type Suggestion, type SuggestionKind } from './completion/complete';
import { monaco } from './monaco';

const { CompletionItemKind, CompletionItemInsertTextRule, CompletionTriggerKind } = monaco.languages;

const ICONS: Record<SuggestionKind, monaco.languages.CompletionItemKind> = {
  column: CompletionItemKind.Field,
  source: CompletionItemKind.Variable,
  table: CompletionItemKind.Struct,
  view: CompletionItemKind.Interface,
  schema: CompletionItemKind.Module,
  join: CompletionItemKind.Reference,
  function: CompletionItemKind.Function,
  type: CompletionItemKind.TypeParameter,
  keyword: CompletionItemKind.Keyword,
};

/** Plugs the completion engine into one editor; `catalog` is read at each request. */
export function provideCompletion(model: monaco.editor.ITextModel, catalog: () => Catalog): monaco.IDisposable {
  return monaco.languages.registerCompletionItemProvider('pgsql', {
    triggerCharacters: ['.', ' ', '"', '(', ':'],
    provideCompletionItems(target, position, context) {
      // Providers are shared by all the editors of a language.
      if (target !== model) return null;
      const found = complete(model.getValue(), model.getOffsetAt(position), catalog());
      if (!found) return null;
      // A space or a parenthesis opens the list only where a name is expected.
      const opening = context.triggerKind === CompletionTriggerKind.TriggerCharacter;
      if (opening && !found.eager && context.triggerCharacter !== '"' && context.triggerCharacter !== ':') return null;

      const range = monaco.Range.fromPositions(model.getPositionAt(found.start), model.getPositionAt(found.end));
      const called = model.getValue().charAt(found.end) === '(';
      return { suggestions: found.suggestions.map((item, index) => toItem(item, index, range, called)) };
    },
  });
}

function toItem(item: Suggestion, index: number, range: monaco.Range, called: boolean): monaco.languages.CompletionItem {
  const isCall = item.kind === 'function' && !called;
  return {
    label: { label: item.label, description: item.detail },
    kind: ICONS[item.kind],
    range,
    filterText: item.filterText,
    // Within a rank, keeps the given order: columns stay as declared in their table.
    sortText: `${item.rank}${String(index).padStart(6, '0')}`,
    insertText: isCall ? `${item.insertText}($0)` : item.insertText,
    insertTextRules: isCall ? CompletionItemInsertTextRule.InsertAsSnippet : undefined,
  };
}
