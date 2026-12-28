import type { Condition, ErrorCode, Finish, Price } from '@/api/client';

const fr = {
  // Settings
  settings: 'Paramètres',
  appLanguage: "Langue de l'application",
  deviceLanguage: "Celle de l'appareil",
  server: 'Adresse du serveur',
  serverHint: 'Par exemple https://mtg.exemple.fr ou 192.168.1.20.',
  serverTitle: 'Ton serveur',
  serverIntro: "L'application se connecte au serveur qui garde ta collection. Indique son adresse.",
  useServer: 'Se connecter à ce serveur',
  changeServer: 'Changer de serveur',
  changeServerHint: 'Tu devras te reconnecter. Ta collection reste sur son serveur.',
  sameServer: 'Tu utilises déjà ce serveur.',
  serverErrors: {
    invalid: "Cette adresse n'est pas valable.",
    unreachable: "Aucune réponse à cette adresse. Vérifie qu'elle est exacte et que le serveur est démarré.",
    foreign: "Cette adresse répond, mais ce n'est pas un serveur MTG.",
    down: 'Le serveur répond, mais sa base de données est arrêtée.',
    mixed: "Cette page est en https : le navigateur l'empêche de joindre un serveur en http.",
  },
  account: 'Compte',
  logOut: 'Se déconnecter',

  // Login
  login: 'Connexion',
  loginTitle: 'Ma collection Magic',
  email: 'E-mail',
  password: 'Mot de passe',
  logIn: 'Se connecter',

  // Collection
  collection: 'Ma collection',
  addCard: 'Ajouter une carte',
  filter: 'Filtrer',
  filterHint: 'Nom ou édition',
  noMatch: 'Aucune carte ne correspond à ce filtre.',
  empty: 'Ta collection est vide. Commence par ajouter une carte.',
  retry: 'Réessayer',
  loading: 'Chargement',
  withdrawn: 'Carte retirée du catalogue',
  localCopy: (date: string) => ` En attendant, voici la copie du ${date}, sans modification possible.`,
  counts: (copies: number, estimated: number, unpriced: number) =>
    [
      `${copies} ${copies > 1 ? 'cartes' : 'carte'}`,
      estimated ? `${estimated} au prix estimé` : '',
      unpriced ? `${unpriced} sans prix` : '',
    ].filter(Boolean).join(', '),

  // Adding
  search: 'Rechercher',
  byPhoto: 'Par photo',
  byNumber: 'Par numéro',
  byName: 'Par nom',
  cardLanguage: 'Langue de la carte',
  shoot: 'Photographier la carte',
  pickPhoto: 'Choisir une photo',
  photoHint: 'Place la carte dans le cadre, bien éclairée et sans reflet. Le bas de la carte doit être net.',
  allowCamera: "Autoriser l'appareil photo",
  cameraWhy: "L'appareil photo sert à lire les cartes. Les photos restent sur ton téléphone.",
  cameraRefused: "L'appareil photo n'est pas autorisé. Tu peux l'autoriser dans les réglages du téléphone, ou choisir une photo.",
  photoUnread: "La photo n'a pas pu être lue. Réessaie.",
  anotherPhoto: 'Reprendre une photo',
  unrecognized: 'Carte non reconnue. Reprends la photo de plus près, ou cherche-la par numéro ou par nom.',
  checkName: "Le nom n'a pas pu être vérifié : compare bien l'image avec ta carte.",
  set: 'Édition',
  setHint: 'Le code de 3 à 5 lettres ou chiffres, en bas à gauche de la carte.',
  number: 'Numéro',
  missingNumber: "Indique l'édition et le numéro.",
  find: 'Trouver la carte',
  name: 'Nom de la carte',
  nameHint: 'Dans la langue de la carte ou en anglais, 2 lettres minimum.',
  noCard: 'Aucune carte trouvée.',
  whichSet: (name: string) => `Quelle édition de ${name} ?`,
  otherLanguage: (asked: string, found: string) =>
    `Cette carte n'existe pas en ${asked.toLowerCase()} dans le catalogue. Voici la version en ${found.toLowerCase()}.`,
  quantity: 'Quantité',
  badQuantity: 'La quantité doit être un nombre entre 1 et 10 000.',
  condition: 'État',
  finish: 'Finition',
  copyLanguage: 'Langue de ton exemplaire',
  add: 'Ajouter à ma collection',
  cancel: 'Annuler',
  added: (n: number, name: string) => `Ajouté : ${n} × ${name}`,

  // Detail
  detail: 'Détail',
  copyIn: (name: string) => `Langue : ${name}`,
  unitPrice: (price: string) => `Prix à l'unité : ${price}`,
  priceDate: (date: string) => `Prix du ${date}`,
  finishPrice: (finish: string, price: string) => `${finish} : ${price}`,
  back: 'Retour à la collection',
  save: 'Enregistrer',
  saved: 'Modification enregistrée.',
  otherLine: "Voir l'autre ligne",
  remove: 'Supprimer',
  confirmRemove: (n: number) => `Supprimer ${n > 1 ? `les ${n} exemplaires` : 'cet exemplaire'} de ta collection ?`,
  yesRemove: 'Oui, supprimer',
  keep: 'Non, garder',

  printing: (set: string, code: string, number: string) => `${set} (${code.toUpperCase()}) n° ${number}`,
  noPrice: 'Prix indisponible',
  estimated: 'estimé',
  conditions: {
    NM: 'NM, proche du neuf',
    LP: 'LP, légèrement jouée',
    MP: 'MP, jouée',
    HP: 'HP, très jouée',
    DMG: 'DMG, abîmée',
  } as Record<Condition, string>,
  finishes: { nonfoil: 'Normale', foil: 'Foil', etched: 'Etched' } as Record<Finish, string>,
  languages: {
    fr: 'Français', en: 'Anglais', de: 'Allemand', es: 'Espagnol', it: 'Italien', pt: 'Portugais', ja: 'Japonais',
    ko: 'Coréen', ru: 'Russe', zhs: 'Chinois simplifié', zht: 'Chinois traditionnel',
  } as Record<string, string>,
  symbols: {
    W: 'blanc', U: 'bleu', B: 'noir', R: 'rouge', G: 'vert', C: 'incolore', S: 'neigeux', P: '2 points de vie',
    H: 'une couleur ou 2 points de vie', T: 'engager', Q: 'dégager', E: 'énergie',
  } as Record<string, string>,
  or: 'ou',
  errors: {
    unreachable: 'Serveur injoignable. Vérifie ta connexion, puis réessaie.',
    invalid_request: 'Le serveur a refusé cette demande : une valeur est incorrecte.',
    card_not_found: 'Aucune carte avec cette édition et ce numéro. Vérifie ce qui est écrit en bas de la carte.',
    internal: 'Le serveur a rencontré une erreur. Réessaie dans un instant.',
    unauthorized: 'Ta session a expiré, reconnecte-toi.',
    invalid_credentials: 'E-mail ou mot de passe incorrect.',
    registration_closed: 'Les inscriptions sont fermées.',
    invalid_invite: "Code d'invitation incorrect.",
    email_taken: 'Un compte existe déjà avec cet e-mail.',
    rate_limited: 'Trop de tentatives. Réessaie dans quelques minutes.',
    item_not_found: "Cette ligne n'existe plus dans ta collection.",
    variant_exists: 'Tu as déjà une ligne avec cette carte, cet état et cette finition.',
  } as Record<ErrorCode, string>,
};

const en: typeof fr = {
  settings: 'Settings',
  appLanguage: 'Language of the app',
  deviceLanguage: 'That of the device',
  server: 'Server address',
  serverHint: 'For instance https://mtg.example.org or 192.168.1.20.',
  serverTitle: 'Your server',
  serverIntro: 'The app connects to the server that keeps your collection. Enter its address.',
  useServer: 'Connect to this server',
  changeServer: 'Change server',
  changeServerHint: 'You will have to log in again. Your collection stays on its server.',
  sameServer: 'You are already using this server.',
  serverErrors: {
    invalid: 'This address is not valid.',
    unreachable: 'No answer at this address. Check that it is right and that the server is running.',
    foreign: 'Something answers at this address, but it is not an MTG server.',
    down: 'The server answers, but its database is down.',
    mixed: 'This page uses https: the browser does not let it reach an http server.',
  },
  account: 'Account',
  logOut: 'Log out',

  login: 'Log in',
  loginTitle: 'My Magic collection',
  email: 'Email',
  password: 'Password',
  logIn: 'Log in',

  collection: 'My collection',
  addCard: 'Add a card',
  filter: 'Filter',
  filterHint: 'Name or set',
  noMatch: 'No card matches this filter.',
  empty: 'Your collection is empty. Start by adding a card.',
  retry: 'Try again',
  loading: 'Loading',
  withdrawn: 'Card withdrawn from the catalogue',
  localCopy: (date) => ` Meanwhile, here is the copy of ${date}, which cannot be changed.`,
  counts: (copies, estimated, unpriced) =>
    [
      `${copies} ${copies === 1 ? 'card' : 'cards'}`,
      estimated ? `${estimated} at an estimated price` : '',
      unpriced ? `${unpriced} without price` : '',
    ].filter(Boolean).join(', '),

  search: 'Search',
  byPhoto: 'By photo',
  byNumber: 'By number',
  byName: 'By name',
  cardLanguage: 'Language of the card',
  shoot: 'Take a photo of the card',
  pickPhoto: 'Choose a photo',
  photoHint: 'Place the card in the frame, well lit and without glare. The bottom of the card must be sharp.',
  allowCamera: 'Allow the camera',
  cameraWhy: 'The camera is used to read the cards. Photos stay on your phone.',
  cameraRefused: 'The camera is not allowed. You can allow it in the settings of the phone, or choose a photo.',
  photoUnread: 'The photo could not be read. Try again.',
  anotherPhoto: 'Take another photo',
  unrecognized: 'Card not recognized. Take the photo from closer, or find the card by number or by name.',
  checkName: 'The name could not be checked: compare the picture with your card.',
  set: 'Set',
  setHint: 'The code of 3 to 5 letters or digits, at the bottom left of the card.',
  number: 'Number',
  missingNumber: 'Enter the set and the number.',
  find: 'Find the card',
  name: 'Name of the card',
  nameHint: 'In the language of the card or in English, 2 letters at least.',
  noCard: 'No card found.',
  whichSet: (name) => `Which edition of ${name}?`,
  otherLanguage: (asked, found) => `The catalogue does not have this card in ${asked}. Here is the ${found} one.`,
  quantity: 'Quantity',
  badQuantity: 'The quantity must be a number from 1 to 10,000.',
  condition: 'Condition',
  finish: 'Finish',
  copyLanguage: 'Language of your copy',
  add: 'Add to my collection',
  cancel: 'Cancel',
  added: (n, name) => `Added: ${n} × ${name}`,

  detail: 'Detail',
  copyIn: (name) => `Language: ${name}`,
  unitPrice: (price) => `Price each: ${price}`,
  priceDate: (date) => `Price of ${date}`,
  finishPrice: (finish, price) => `${finish}: ${price}`,
  back: 'Back to the collection',
  save: 'Save',
  saved: 'Change saved.',
  otherLine: 'See the other line',
  remove: 'Remove',
  confirmRemove: (n) => `Remove ${n > 1 ? `the ${n} copies` : 'this copy'} from your collection?`,
  yesRemove: 'Yes, remove',
  keep: 'No, keep',

  printing: (set, code, number) => `${set} (${code.toUpperCase()}) #${number}`,
  noPrice: 'No price',
  estimated: 'estimated',
  conditions: {
    NM: 'NM, near mint',
    LP: 'LP, lightly played',
    MP: 'MP, moderately played',
    HP: 'HP, heavily played',
    DMG: 'DMG, damaged',
  },
  finishes: { nonfoil: 'Regular', foil: 'Foil', etched: 'Etched' },
  languages: {
    fr: 'French', en: 'English', de: 'German', es: 'Spanish', it: 'Italian', pt: 'Portuguese', ja: 'Japanese',
    ko: 'Korean', ru: 'Russian', zhs: 'Simplified Chinese', zht: 'Traditional Chinese',
  },
  symbols: {
    W: 'white', U: 'blue', B: 'black', R: 'red', G: 'green', C: 'colorless', S: 'snow', P: '2 life',
    H: 'one color or 2 life', T: 'tap', Q: 'untap', E: 'energy',
  },
  or: 'or',
  errors: {
    unreachable: 'The server cannot be reached. Check your connection, then try again.',
    invalid_request: 'The server refused this request: a value is wrong.',
    card_not_found: 'No card with this set and number. Check what is written at the bottom of the card.',
    internal: 'The server had an error. Try again in a moment.',
    unauthorized: 'Your session has expired, log in again.',
    invalid_credentials: 'Wrong email or password.',
    registration_closed: 'Registration is closed.',
    invalid_invite: 'Wrong invite code.',
    email_taken: 'An account already exists with this email.',
    rate_limited: 'Too many attempts. Try again in a few minutes.',
    item_not_found: 'This line is no longer in your collection.',
    variant_exists: 'You already have a line with this card, condition and finish.',
  },
};

/** The words of a language, with the ways to write amounts and dates in it. */
function complete(words: typeof fr, locale: string) {
  const euro = new Intl.NumberFormat(locale, { style: 'currency', currency: 'EUR' });
  const euros = (cents: number): string => euro.format(cents / 100);
  return {
    ...words,
    euros,
    price: (p: Price): string =>
      p.eur_cents === null ? words.noPrice : euros(p.eur_cents) + (p.estimated ? ` (${words.estimated})` : ''),
    date: (when: string | number): string => new Date(when).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' }),
    /** A symbol in words: "G/W" is green or white. */
    symbol: (code: string): string => code.split('/').map((c) => words.symbols[c] ?? c).join(` ${words.or} `),
    language: (code: string): string => words.languages[code] ?? code.toUpperCase(),
  };
}

export type Texts = ReturnType<typeof complete>;
export type Language = 'fr' | 'en';
export type LanguageChoice = 'auto' | Language;

export const texts: Record<Language, Texts> = { fr: complete(fr, 'fr-FR'), en: complete(en, 'en-IE') };
/** Each language in its own words, so that anyone can find theirs. */
export const languageNames: Record<Language, string> = { fr: 'Français', en: 'English' };

type Device = { languageCode: string | null; languageScriptCode?: string | null } | undefined;

export function appLanguage(choice: LanguageChoice, device: Device): Language {
  if (choice !== 'auto') return choice;
  return device?.languageCode === 'fr' ? 'fr' : 'en';
}

/** The language in which cards are first looked for. Magic has more languages than this app. */
export function cardLanguage(choice: LanguageChoice, device: Device): string {
  if (choice !== 'auto') return choice;
  const code = device?.languageCode ?? '';
  if (code === 'zh') return device?.languageScriptCode === 'Hant' ? 'zht' : 'zhs';
  return code in fr.languages ? code : 'en';
}
