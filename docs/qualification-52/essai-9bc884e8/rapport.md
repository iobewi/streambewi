# #52 : essai diagnostique du candidat classique `9bc884e8`

**STOP/PLAY cycle 1 : FAIL. Essai arrêté ; cycles 2 et 3 non exécutés. Candidat non qualifié.**

Le firmware a **accepté et validé** la réouverture et servi de l'audio : aucun refus, aucune annulation ni aucun
remplissage par des zéros dans les commandes tracées. Après la huitième ligne, plus rien, alors qu'il restait 4 places.
**Arrêt des demandes par le lecteur ou commande restée en cours : INDÉTERMINÉ** (règle convenue : une commande en
cours ne peut pas être exclue).

## Candidat et livraison (heures UTC ; locale : +1 h)

- Source `9bc884e8c26c12f88873a4c621cfca3b582be2aa` (`qual/52-classic`, non publiée), `board-devkitc-1,qual`.
- Application `2cd9cc9196ed689fd6ec1757754854a32f138bbb44cdc4350cbf91bb4ff0e6cf`, 1 361 712 octets, `0x50000`, fin
  arrondie exclue `0x19D000`. ELF `a61aa7de45000e53cbad103bef33549e0cb548b76affa349015767467b8fe795`, pile réservée
  39 992 octets.
- Avant écriture : identité conforme, table classique identique à la référence, application installée
  `2e0d4bfc…33cc` conforme (empreinte complète).
- Après écriture (16:46:12) : relecture conforme (16:48:12), table inchangée. Un seul `return_console` (16:48:13), un
  seul démarrage. Chargeur et configuration non relus (écriture limitée à l'application). L'identité du firmware
  repose sur la relecture.
- Contrôle de 16:40:39 à 16:55:09. La console a été ouverte avant livraison ; les deux premières lignes du journal de
  livraison sont horodatées à rebours d'une seconde (horloge du poste).
- Adroit Jazz Underground (station 3).

## Démarrage

Observation opérateur : « son ok seul ».

- Disque présenté à 16:48:21. Ouverture tracée à partir de 16:48:24 (voir tableau).
- **16:48:25 à 16:48:42 : 312 secteurs `Expired` remplacés par des zéros** (19 plages entre les LBA 291 et 1776 ;
  65 lignes `WARN`). La trace `qual-read` était déjà épuisée : leur chemin n'est pas tracé. L'opérateur n'a pas
  signalé de coupure (question posée au moment du STOP, réponse « stop »).
- Ensuite, aucun nouveau remplissage. `consumed` suit le direct à environ 82 à 84 Kio (relevés de 16:49:57 et
  16:50:20), ce que les relevés du candidat `1a81ad53` ne montraient pas.

## STOP/PLAY cycle 1

| Horodatage (réception par le poste) | Événement |
|---|---|
| 16:51:07 | « stop » reçu de l'opérateur |
| 16:52:09 | demande de PLAY (après au moins 60 s) |
| 16:52:21 | lignes `qual-read` de la réouverture |
| 16:53:00 | « le play fait rien » reçu |
| 16:54:45 | dernier relevé ; API « lecture : non », Wi-Fi, flux et USB prêts |

L'heure exacte de l'appui n'est pas mesurée. Capture maintenue 105 s après le message d'échec, environ 2 min 20 après
les lignes de la réouverture, sans nouvel appui demandé.

## Comparaison : ouverture réussie (démarrage) et PLAY raté

| # | Démarrage, son audible | PLAY du cycle 1, silence |
|---|---|---|
| métadonnées | `0`, `0`, `0`, `259`, puis `1`, `259` | `259`, `1`, `259` |
| 1 | `261`×1, 1 prêt, validé, nouveau mappage | `261`×1, 1 prêt, validé, nouveau mappage (origine 8199168) |
| 2 | `261`×1, validé | `261`×1, validé |
| 3 | `262`×1, validé | `262`×1, validé |
| 4 | `263`×1, validé | `263`×1, validé |
| 5 | `261`×1, 1 prêt, non validé (relecture) | `261`×1, 1 prêt, non validé (relecture) |
| ensuite | `1`, `2` (FAT), `261`×4, `265`×4 (4 prêts chacun), `3` (FAT), fin de la fenêtre de trace | **aucune ligne** (4 places restantes) |

Toutes les commandes tracées : `Completed`, `zero_fill=0`. Au PLAY raté, aucune ligne `unavailable sector` ni
ZeroFill. `consumed` reste à 8200704, soit l'origine + 1 536 octets.

Cette comparaison oppose un **démarrage** à un **PLAY après STOP** : ce n'est pas un PLAY réussi après STOP, aucun
n'ayant été obtenu avec ce candidat. Les cinq premières lectures sont les mêmes que celles relevées avec `670bb4b`,
dans les réussites comme dans les échecs.

## Ce que l'essai établit, et ce qu'il n'établit pas

- **Chemins non empruntés à ce PLAY, d'après la trace** : refus de recalage, annulation, secteurs à zéro.
- **Le défaut corrigé par `ca2dd8c` n'a pas eu l'occasion d'agir à ce PLAY** : aucun saut de secteur vers l'avant
  n'apparaît avant l'arrêt. L'échec survient avant ce cas.
- **Non établi** : si le lecteur a cessé de demander ou si une commande est restée en cours. La cinquième commande
  tracée est terminée (`Completed`, donc données et CSW envoyés). Aucune attente de données n'a produit de ligne ni
  de ZeroFill dans les 90 s ; un transfert USB bloqué ne produirait toutefois aucune ligne avant une
  réinitialisation, que l'essai n'a pas provoquée.
- **La cause du silence n'est pas établie.** La trace écrite immédiatement sur la console modifie le rythme des
  échanges ; son effet n'est pas mesuré. L'échec avait déjà été observé sans cette trace (`1a81ad53`).
- Zéros du démarrage : **hypothèse non tracée**. D'après le code, toute commande intermédiaire, y compris une lecture
  de la FAT, annule la première des deux lectures adjacentes attendues ; au démarrage, des lectures de la FAT
  s'intercalent (`1`, `2`, `3`). Tant que le suivi n'est pas rétabli, un secteur expiré n'est pas recalé. Rien ne
  démontre que c'est ce qui s'est produit.

## Mémoire

4 relevés : **pic de pile 28 096 octets (limite convenue 31 800)**, marge minimale 11 896 sur 39 992 réservés, motif
de sondage non épuisé. Tas : minimum libre total 18 528 octets. Essai écourté : ces valeurs ne couvrent pas le reste
de la campagne.

## Preuves

`evidence/` (console nettoyée, journal de livraison, horodatages des actions, état API à l'échec, build),
`portage-patches/`, `banc-trace-hors-carte.txt` (sortie du banc temporaire exécuté avant livraison).

## État laissé

`9bc884e8` sur la carte, contrôle libéré. Aucun autre redémarrage, flash, changement de configuration, publication,
fusion ou clôture. **État affiché par le Metronic à l'échec : à compléter par l'opérateur.** Jeton à révoquer.
