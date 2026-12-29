# Notified
Bot Twitch, alertes et widgets de stream en Rust (GPUI). Licence MIT.

`cargo run --release` (Docker requis pour le JS).

- Connexion : pseudo du bot, chaîne, jeton OAuth (`chat:read chat:edit moderator:read:followers`). Pour les follows, le compte du jeton doit être le streamer ou un modérateur. Stocké en clair dans le dossier de config.
- Ou bouton « Connecter Twitch » : crée une application de type « Public » sur dev.twitch.tv/console et colle son Client ID.
- Règles : déclencheur `!commande`, `follow`, `bits`, `sub`, `resub`, `gift` ou `raid`. Variables `{user}`, `{args}`.
- JS : la sortie de `console.log` part dans le chat ; lire `process.env.USER` et `process.env.ARGS`. Conteneur sans réseau.
- OBS : source navigateur 800×600 sur http://127.0.0.1:4747 (activer « Contrôler l'audio via OBS »).
