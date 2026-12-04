-- Privacy: AdSense will never be activated (Google rejects the whole
-- clerely.fr domain, subdomains included), so declaring it as a
-- processor is inaccurate. Also declares the first-party funnel
-- measurement shipped in 0045. Standalone rewrite of the full page,
-- same pattern as 0032.
UPDATE pages SET content = $c$
<h2>Responsable de traitement</h2>
<p>Blind'All Music — Clère Kévin, Clere'ly Design (<a href="mailto:clerelydesign@gmail.com">clerelydesign@gmail.com</a>).</p>
<h2>Données collectées</h2>
<p><strong>Compte</strong> : pseudonyme, adresse e-mail, mot de passe (haché). <strong>Connexions OAuth</strong> (Google, Discord…) : identifiant du fournisseur uniquement. <strong>Jeu</strong> : scores, XP, historique de parties. <strong>Mesure d'audience interne</strong> : événements de parcours (pages vues, actions de jeu) rattachés à un identifiant de visiteur technique stocké sur votre appareil, sans cookie tiers, sans revente ni croisement externe — utilisés uniquement pour améliorer le produit. <strong>Technique</strong> : adresse IP (anti-abus, journaux), navigateur.</p>
<h2>Sous-traitants</h2>
<ul>
<li><strong>Stripe</strong> (Stripe Payments Europe, Dublin) : traitement des paiements des abonnements (Blind'All Plus/Pro). Blind'All Music ne stocke aucune donnée bancaire ; Stripe traite vos données selon sa propre politique de confidentialité et les garanties UE-États-Unis (Data Privacy Framework).</li>
<li><strong>IONOS</strong> (Allemagne/France) : hébergement des serveurs et bases de données.</li>
<li><strong>Google / Gmail SMTP</strong> (Google Ireland Ltd) : relais des e-mails transactionnels (vérification, mot de passe, bienvenue) — votre adresse e-mail et le contenu du message transitent par les serveurs Google.</li>
</ul>
<h2>Durées de conservation</h2>
<ul>
<li>Compte actif : jusqu'à suppression de compte (droit à l'effacement).</li>
<li>Journaux techniques : 12 mois maximum.</li>
<li>Événements de mesure d'audience : 13 mois maximum.</li>
<li>Données comptables liées aux paiements (factures Stripe) : 10 ans (obligations comptables, art. L123-22 Code de commerce).</li>
<li>Invités : données de jeu conservées puis rattachées au compte en cas d'inscription.</li>
</ul>
<h2>Cookies</h2>
<p>Cookies techniques indispensables (session, préférences) — pas de consentement requis. Aucun cookie publicitaire ni traceur tiers n'est déposé : le site ne diffuse pas de publicité.</p>
<h2>Vos droits (RGPD)</h2>
<p>Accès, rectification, effacement, portabilité, opposition : écrivez à <a href="mailto:clerelydesign@gmail.com">clerelydesign@gmail.com</a> ou utilisez « Supprimer mon compte » dans les paramètres. Réclamation : CNIL, <a href="https://www.cnil.fr" target="_blank" rel="external nofollow">cnil.fr</a>.</p>
$c$, updated_at = NOW()
WHERE slug = 'politique-de-confidentialite';
