# Campagne ring PSRAM — bilan partiel (2026-12-03, UTC)

## Livraison
- deliver.py interrompu par le délai de 580 s pendant l'écriture (relectures redondantes du script) ; journal IDLab : flash.program annulé.
- Relecture ensuite : application 77fcd7ad… PASS, chargeur/table et configuration inchangés (verify.py, 07:49-07:51).
- Ligne `psram: … audio ring …` non capturée (journal tronqué : « INFO - strex3 »). PSRAM déduite du comportement : le firmware
  s'arrête avant le Wi-Fi sans elle, et le prébuffer dépasse 128 Kio.

## Essai 1, TorontoCast (continu) : FAIL
- Sélection 07:53:08, disque de retour en 6,7 s. Opérateur : coupures, puis plus d'USB.
- Sessions MSC recommencées toutes les ~7 s, 3 REBASE ; plus aucune lecture après 07:54:40. Carte saine, aucun panic.
- Producteur sans lecteur : 15,7 ko/s (07:55:11 -> 07:57:11). Flux : 320 kbit/s (40 ko/s) ; depuis le PC : 48 ko/s sur 30 s.
- Hypothèse (non démontrée) : tampon de réception TCP de 4096 o (app/src/stream.rs:676, identique en b0f89ad) et serveur lointain
  (connexion TCP 89 ms, contre ~16 ms WalmRadio et ~9 ms Radio France).

## Non faits : Jazz, Classic, France Inter.
