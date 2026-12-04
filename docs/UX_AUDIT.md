# Audit UX et plan de correction

Date: 2026-12-04. Base: audit statique du code frontend (aucun test production).

## Synthèse

Le produit a de bonnes bases: entrée en room sans inscription, rooms live,
scores, ELO, niveaux, équipes, duels, daily, mode TV et pad. Le problème
principal est la continuité du parcours: redirections perdues, erreurs
silencieuses, incohérences invité/membre, première partie peu guidée.

## Problèmes critiques (P0)

1. Checkout Stripe accessible aux anonymes/invités sans compte persistent
   (`web/src/pages/premium.rs`): risque de paiement non rattaché.
2. Login/register redirigent toujours vers `/`: perte de la destination
   initiale (mini-jeu, room, premium) et abandon du funnel.
3. Hydratation `/joined` en room: échec silencieux, écran de chargement
   infini, pas de retry.
4. Mini-jeux: la page index suggère qu'un invité peut jouer ("Log in to save
   your scores") mais le jeu exige un compte via MemberGate.

## Problèmes majeurs (P1)

5. Pas d'onboarding de première partie (écouter, répondre, scoring).
6. Audio: le navigateur exige un geste. Mitigation présente (lecture muette
   + bouton) mais l'étape doit devenir volontaire et claire.
7. Création de room: grande page d'édition intimidante au lieu d'un
   assistant simple (nom, playlist, démarrer).
8. Catalogue accueil: erreur réseau affichée comme un état vide.
9. Service worker: `controllerchange` recharge la page même en plein round.
10. Invite d'installation: affichage trop précoce sur iOS, dismissal non
    persisté.

## Problèmes moyens (P2)

11. Bouton "Login" sur les rooms protégées par mot de passe (confusion avec
    l'authentification).
12. Anti-triche changement d'onglet: règle découverte au moment de la
    sanction, pénalise les interruptions mobiles légitimes.
13. Pitch Plus affiché avant la preuve de valeur sur l'accueil desktop.
14. Fonctions sociales (équipes) peu visibles, boucle sociale sous-exploitée.
15. Labels de formulaires non associés aux champs (login, register).
16. Actions de room en mobile: icônes seules peu découvrables.
17. États vides sans prochaine action.
18. Internationalisation incohérente (docs en français, 404 française).

## Plan de correction

### Phase 1: fuites critiques (cette itération)

- [x] `next` param sur login/register, propagé depuis MemberGate, premium,
  rooms, require_registered. Validation: chemins internes uniquement.
- [x] Premium: checkout réservé aux comptes persistants, redirection
  login/register sinon.
- [x] Room: erreur explicite + bouton réessayer sur `/joined`.
- [x] Mini-jeux: copy honnête sur l'inscription requise + retour au jeu
  après inscription grâce au `next`.

### Phase 2: première partie (cette itération)

- [x] Service worker: reload différé hors room, pas de reload en plein round.
- [x] Accueil: état d'erreur distinct + retry.
- [x] Onboarding premier round (3 étapes, dismiss persistant).
- [x] Activation audio: bouton plus explicite dès l'entrée en room en cours.

### Phase 3: correctifs rapides (cette itération)

- [x] Libellé "Entrer dans la room" pour les rooms protégées.
- [x] Install prompt: dismissal persisté, affichage différé.
- [x] Labels associés aux champs login/register.

### Phase 4: activation et rétention (cette itération)

- [x] Assistant de création de room en 2 étapes (nom, playlist) avec
  attache automatique et arrivée directe dans la room jouable.
- [x] Pitch Plus repositionné après la preuve de valeur dans la sidebar
  (rooms live et classement d'abord).
- [x] CTA social post-round: bouton "Invite friends" dans la modale de
  podium (copie du lien de la room au moment de plus fort engagement).
- [x] Règle anti-triche expliquée dans l'onboarding premier round.
- [x] États vides accueil avec actions concrètes (mini-jeu, création).

### Travaux ultérieurs

Tous les chantiers de l'audit sont fermés (itérations 1 à 3). Le funnel
est instrumenté, les mesures diront ce qui mérite la prochaine passe.

## Journal d'implémentation

### 2026-12-04, itération 1

Phase 1 (P0), tout corrigé:

- `next` param sur login/register avec validation des chemins internes
  (`auth::safe_next`, `auth::auth_link`). Propagé depuis MemberGate,
  require_registered, premium et la déconnexion invité de la navbar.
  OAuth: `next` persisté en localStorage pendant le round trip provider
  et restauré au callback.
- Premium: anonymes et invités ne vont plus jamais sur Stripe. Le bouton
  devient "Create a free account" et mène à `/register?next=/premium`.
  Url Stripe vide pour un membre: bouton désactivé au lieu d'un checkout
  cassé.
- Room `/joined`: échec visible avec message, bouton "Retry" (reload
  propre du flux d'entrée) et lien de retour accueil.
- Mini-jeux: copy honnête, l'inscription est requise et présentée comme
  telle avant le clic, avec conservation des stats invité.

Phase 2 (P1), tout corrigé:

- Service worker: pas de reload automatique dans une room
  (`/rooms/:id`, `/live`, `/pad`). Reload différé à la prochaine visite
  hors jeu + toast "A new version is available" avec reload manuel.
- Accueil: erreur de chargement distincte de l'état vide, avec retry.
- Onboarding premier round: modale 3 étapes (écouter, répondre, scoring)
  + explication du déblocage audio, dismissal persisté.
- Bouton "Enable sound": sous-titre explicite et position au-dessus de
  la navbar mobile.

Phase 3 (P2 quick wins), tout corrigé:

- Rooms protégées: bouton "Enter the room" au lieu de "Login".
- Install prompt: dismissal persisté, pas d'affichage iOS à la première
  visite.
- Labels login/register associés aux champs (for/id), lien
  "Already have an account? Log in" ajouté sur register.
- 15 nouvelles clés i18n en fr/en/es.

Phase 4 (activation et rétention), tout corrigé:

- Création de room transformée en assistant 2 étapes: nom + catégorie,
  puis choix de la playlist (cartes sélectionnables avec nombre de
  morceaux, première playlist présélectionnée). La playlist est
  attachée automatiquement après création et l'utilisateur arrive
  directement dans la room jouable au lieu de la page d'édition complexe.
  Un échec d'attache n'est pas bloquant (possible depuis l'édition).
  Indicateur d'étapes en haut du formulaire.
- Pitch Plus déplacé après les rooms live et le top 10 dans la sidebar:
  la preuve de valeur passe avant l'argumentaire payant.
- Modale de fin de round: bouton "Invite friends" copiant le lien de la
  room, au moment de plus fort engagement (podium).
- Onboarding premier round: ajout de l'explication préventive de la
  règle anti-triche (quitter l'onglet bloque la réponse jusqu'au
  morceau suivant).
- États vides accueil: le cas générique propose un mini-jeu et la
  création de room au lieu d'une impasse.
- 9 nouvelles clés i18n en fr/es pour cette phase.

### Vérifications 2026-12-04 (stack Docker local)

- `cargo check` blindall-web: OK.
- Premium anonyme: après consentement, le bouton est "Créer un compte
  gratuit" vers `/register?next=%2Fpremium`, plus jamais Stripe. Vérifié
  au navigateur.
- Inscription avec `next`: redirection vers `/premium` après le succès.
  Vérifié au navigateur.
- MemberGate `/minigames/quiz`: liens register et login avec
  `next=/minigames/quiz`. Vérifié.
- Room `/rooms/demo`: modale d'onboarding affichée en français à la
  première visite, dismissal persisté, absente au rechargement. Vérifié.
- Bouton son: sous-titre "Touchez pour entendre la musique, la partie
  continue" visible. Vérifié.
- Labels register: les champs ont des noms accessibles. Vérifié.

### 2026-12-04, itération 2: instrumentation funnel

L'instrumentation du funnel (dernier chantier majeur de l'audit) est en
place:

- Table `funnel_events` (migration 0045): event, visitor_id anonyme
  persistant, user_id optionnel attaché par le token bearer, session_id
  par onglet, UTM en première touche, properties JSONB bornées.
- Endpoint public `POST /api/v1/events`: whitelist stricte des noms
  d'événements, batch capé à 20, champs tronqués, jamais d'erreur
  visible côté client (202 systématique).
- Tracker frontend `web/src/track.rs`: buffer en mémoire, flush toutes
  les 8 s et au `pagehide`, échecs silencieux (l'analytics ne doit
  jamais dégrader le produit). UTM capturés en first-touch et joints à
  chaque événement.
- Événements câblés: home_viewed, room_card_clicked, guest_created,
  room_joined, room_join_failed, audio_unlocked, first_answer_submitted,
  round_completed, register_started, register_completed, premium_clicked,
  checkout_completed, room_created, first_room_started.
- Dashboard admin: carte "Conversion funnel (30 days)" avec visiteurs
  distincts par étape, regroupés par branche (Play / Account / Revenue /
  Creation) car le funnel n'est pas linéaire, plus les sources UTM.

### 2026-12-04, itération 3: finitions pré-lancement

Les trois derniers chantiers de l'audit sont fermés:

- Accessibilité mobile des actions room: les libellés ne sont plus
  masqués sous `md`. Les boutons passent en colonne (icône + libellé
  0,55 rem, tronqué en ellipsis si nécessaire) dans la barre d'actions
  mobile. Share, TV, Options, Start/Stop, Rankings, Bookmark, Chat
  restent lisibles.
- i18n des pages documentation: vérifié complète. Les clés françaises
  des docs ont leurs traductions en/es dans i18n.rs (y compris les 3
  clés à guillemets échappés), le français passe par le fallback.
  Aucun texte français en dur dans les pages ni les composants
  (scan exhaustif).
- Page 404: n'est plus un texte français en dur. Clé i18n dans les
  trois langues, mise en page cohérente avec le reste de l'app et
  action de sortie "Back to home" (un état d'impasse doit toujours
  proposer une action).

Vérifications itération 3 (stack Docker local, navigateur):

- 404 `/cette-page-nexiste-pas`: fr "Cette page n'existe pas ou a été
  déplacée" + bouton retour accueil, en "This page does not exist or
  has moved." + "Back to home". Vérifié dans les deux langues.
  Note architecture: la 404 visible ne vient pas du fallback Routes
  mais de la route catch-all `/:cat` (CategoryLandingPage), corrigée
  au même endroit que le fallback.
- Docs `/docs/level` en locale en: contenu intégral en anglais.
  Vérifié.
- Actions room sur viewport 616px: chaque bouton affiche icône +
  libellé (Share, TV mode, Options, Rankings, Bookmark, Chat), pas de
  débordement. Vérifié visuellement.
