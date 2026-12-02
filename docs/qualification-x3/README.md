# Qualification X3 — référence matérielle du candidat historique `7ec47f4`

Validée par l'opérateur le 2026-12-02 comme référence de comparaison pour la migration vers les nouvelles bibliothèques
(rolling `37f9ff9`, mp3-stream).

| Flux | Reprises (redémarrages + STOP/PLAY + PAUSE) | Lecture continue 15 min |
|---|---|---|
| CBR 128 kbit/s (« Mon petit France Inter ») | 9/9 | PASS |
| Adroit VBR (« Adroit Jazz Underground ») | 6/9 | PASS |

Récupération par bascule Adroit → CBR → Adroit, sans PLAY : 3/3, hors verdict.

- [`BILAN.md`](BILAN.md) : résultats, récupérations, écarts, lecture.
- `preparation/` : protocole X0/X3, constructeur du fichier C de X0, provenance de l'image (`build-info.txt`, `SHA256SUMS`, `firmware-layout.json`).
- `livraison/` : tentative bloquée avant écriture (application installée inattendue) puis livraison PASS ; scripts, journaux, démarrage, état API.
- `campagne/` : par essai, `uart.log` (heure UTC de réception), `events.log` (transitions `reading` de l'API, ordres), historique retenu, instantanés aux échecs, `observations.txt` des récupérations X2(a) ; sorties `campaign-*.out` ; `capture.py`.

Non versionnés (binaires), empreintes SHA-256 :

- application livrée `7ec47f4` : `f0c52667833c013b021ec2021a1f03104d841ee7df35ad2de933a38fa0ca77ec` (1 241 632 octets) ;
- sauvegarde de l'application remplacée (`aba6ba39`) : `b1b5d20f1386eeb7ff8bbdddb92e08b2ade440b99a1aac6fbfe9ff8f456f55ec` (1 369 424 octets) ;
- lecture partielle de la tentative bloquée : `9506dad97b374ce1838db35d69ccc71457bad0aa5286dbae37411d540c7638d9` (1 365 856 premiers octets de la précédente) ;
- fichiers MP3 de X0 : voir `preparation/README.md`.

Aucun jeton ni secret : les scripts lisent le jeton de carte dans un fichier local 0600, jamais versionné.
