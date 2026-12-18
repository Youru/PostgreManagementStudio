import type { AppError } from './call';

const messages: Record<string, string> = {
  'connection.not_found': "Cette connexion n'existe plus.",
  'connection.invalid': 'Certains champs sont invalides.',
  'connection.unreachable': "Serveur injoignable. Vérifiez l'hôte et le port.",
  'connection.timeout': "Le serveur n'a pas répondu à temps.",
  'connection.authentication_failed': 'Utilisateur ou mot de passe refusé.',
  'connection.unknown_database': "Cette base de données n'existe pas.",
  'connection.tls': 'La connexion chiffrée a échoué. Vérifiez le mode SSL.',
  'connection.closed': 'La connexion au serveur a été perdue.',
  'query.failed': 'Le serveur a refusé la requête.',
  'query.cancelled': 'La requête a été annulée.',
  'query.interrupted': "La connexion a été perdue pendant l'exécution. La requête a peut-être été exécutée : vérifiez avant de la relancer.",
  'query.unsupported_copy': 'COPY depuis STDIN ou vers STDOUT n\'est pas pris en charge.',
  'export.without_rows': 'Cette requête ne renvoie pas de lignes à exporter.',
  'export.file': "Le fichier n'a pas pu être écrit.",
  'import.file': "Le fichier n'a pas pu être lu.",
  'import.psql_script': 'Ce script contient des commandes propres à psql (COPY … FROM stdin, \\connect…), comme ceux de pg_dump en format texte.',
  'table.not_found': "Cette table n'existe plus.",
  'table.unknown_column': 'Une colonne a changé depuis la lecture de la table. Rechargez-la.',
  'table.read_only': 'Les lignes de cette table ne peuvent pas être modifiées.',
  'table.row_changed': "Une ligne a été modifiée ou supprimée entre-temps. Rien n'a été enregistré : rechargez la table.",
  'database.error': 'Le serveur a renvoyé une erreur.',
  'secrets.error': "Le trousseau du système n'est pas accessible.",
  'storage.error': "Les fichiers de l'application ne sont pas accessibles.",
  'storage.corrupt': 'Le fichier des connexions est illisible.',
};

export function describeError(error: AppError): string {
  return messages[error.code] ?? 'Une erreur inattendue est survenue.';
}
