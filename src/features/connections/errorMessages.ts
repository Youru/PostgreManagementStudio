import type { AppError } from '@/shared/api/call';

const messages: Record<string, string> = {
  'connection.not_found': "Cette connexion n'existe plus.",
  'connection.invalid': 'Certains champs sont invalides.',
  'connection.unreachable': "Serveur injoignable. Vérifiez l'hôte et le port.",
  'connection.timeout': "Le serveur n'a pas répondu dans les 10 secondes.",
  'connection.authentication_failed': 'Utilisateur ou mot de passe refusé.',
  'connection.unknown_database': "Cette base de données n'existe pas.",
  'connection.tls': 'La connexion chiffrée a échoué. Vérifiez le mode SSL.',
  'database.error': 'Le serveur a renvoyé une erreur.',
  'secrets.error': "Le trousseau du système n'est pas accessible.",
  'storage.error': "Le fichier des connexions n'est pas accessible.",
  'storage.corrupt': 'Le fichier des connexions est illisible.',
};

export function describeError(error: AppError): string {
  return messages[error.code] ?? 'Une erreur inattendue est survenue.';
}
