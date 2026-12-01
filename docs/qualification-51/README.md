# Qualification diagnostique, PR #51 : une ouverture réussie et une ouverture infructueuse sur Adroit

**Résultat : F04 FAIL au cycle 1** (60 s de STOP ou plus, premier PLAY sans reprise). Campagne arrêtée ; cycles 2 à 5
non exécutés. Démarrage audible au branchement du lecteur : PASS, avec l'écart décrit plus bas. L'ouverture
infructueuse est capturée au niveau des secteurs ; l'ouverture réussie de comparaison ne l'est que partiellement et
n'est pas une reprise après STOP.

**Suite du même jour** : [collecte complémentaire et comparaison de onze ouvertures](collecte-2026-12-01/README.md). Elle
complète et nuance la comparaison de ce rapport, limitée à deux ouvertures.

## Identité

- Source : `670bb4b3c105941ca4c9719460fa8a864ff6f6d4` (`qual/50-opening-diagnostics`, PR #51).
- CI : run 46515123016, artefact 15425925734, archive vérifiée
  `62fb9e88d57abe6d8efcd638e46709186b90c683c5904a729cb4741b55235488`. Aucune recompilation ni nouveau test.
- Configuration `opening-diag` : `usb-debug,board-devkitc-1,opening-diag`, sans les options par défaut.
- Application seule : `176b93c2a8d4e18bd1f5311fb05371f6811beef2466b9e683be369c1162e8993`, 1 292 560 octets,
  `0x50000`, fin par secteurs exclue `0x18C000`.
- Pile réservée : 41 520 octets (minimum au démarrage 36 864 ; objectif de 42 Kio non atteint, accepté par
  l'opérateur). Consommation réelle de pile non mesurée.
- Banc : `board_1`, Metronic 477144, station Adroit Jazz Underground.

## Livraison

- Première tentative : prise de contrôle refusée (`404 device_disconnected`), aucun accès à la carte. Seconde
  tentative après connexion de la carte par l'opérateur.
- Avant écriture : identité, chargeur et table conformes ; application installée lue =
  `9527cc74b3decbacd267654aeb0aa0a2e4986463218b4a99c07e6441067307fa` (`0ff62a2`). Cette lecture montre que la carte
  contenait bien cette image avant la présente écriture ; sa livraison n'avait pas été vérifiée sur journal.
- Après écriture : relecture conforme ; chargeur, table et partition de configuration inchangés.
- Un seul redémarrage demandé (`return_console`), un seul démarrage visible. Contrôle pris de 07:39:42 à 07:56:00 UTC.

## Résultats

Heures UTC (heure locale : +1 h).

| Étape | Observation opérateur | Résultat |
|---|---|---|
| Démarrage | « oui le son a demmarer seul » | PASS |
| F04 cycle 1 | « le play n'a pas repris du premier coup » | **FAIL** |
| F04 cycles 2 à 5 | | NON EXÉCUTÉS |

**Écart au démarrage** : le Metronic n'était pas branché en USB au redémarrage de la carte (07:47:27). Il est apparu
côté USB vers 07:50:00 ; le démarrage vérifié est donc celui **au branchement**. La durée de 30 s n'a pas été
déclarée séparément : la lecture a progressé plus de 90 s dans les traces et l'opérateur a ensuite exécuté la
consigne STOP, conditionnée à cette stabilité.

STOP du cycle 1 : lectures arrêtées vers 07:52:12, traces précédentes sorties et silencieuses depuis 60 s avant la
demande de PLAY. Le nombre total d'appuis de l'opérateur n'est pas établi ; aucun second PLAY n'a été demandé.

## Comparaison des deux ouvertures

| | Réussie (branchement) | Infructueuse (PLAY après STOP) |
|---|---|---|
| Contexte | nouvelle session après énumération USB, mode Protected | session conservée, mode Overwrite, ancien mappage de reprise (`shift=40325120`) |
| Mappage de l'ouverture | `session_start` | `explicit_retry` : origine fraîche, `shift=0`, trame confirmée |
| Métadonnées avant l'en-tête | LBA 0 (×3), 259, puis 1, 259 | 259, 1, 259 |
| Lectures du début du fichier tracées | LBA 261, 261, puis secteurs bruts 1 et 2 | LBA 261, 261, 262, 263, 261 |
| Secteurs bruts complets | 4 (secteurs 0, 0, 1, 2) | 4 (secteurs 0, 0, 1, 2) |
| Ensuite | commande 20 : **lecture du secteur 78760**, `read_rebase`, puis lecture continue | **aucune autre commande READ(10)** (voir ci-dessous) |

- Dans les deux cas : 1 536 octets contigus, trames MPEG-1 couche III valides et alignées (48 kHz), pas d'ID3, les
  deux lectures du secteur 0 identiques. La première trame dépend du réservoir dans les deux cas
  (`main_data_begin` 372 pour la réussie, 491 pour l'infructueuse). **Aucun défaut de format ne les distingue à ce
  niveau d'examen** ; le décodage audio n'a pas été testé.
- Infructueuse : environ 80 ms entre la première et la dernière lecture de secteur ; position consommée figée à
  12581856 (trois secteurs après l'origine) aux relevés de 07:54:35 et 07:55:38 ; API « lecture : non » à 07:56:00.
- Avant le STOP, la lecture en cours se trouvait vers le secteur 88056 (calcul depuis `read_end`, origine et
  `shift`). Aucune lecture à une position éloignée n'apparaît après la réouverture infructueuse.

### Pourquoi « aucune autre commande » est une déduction solide, mais une déduction

Après la dernière commande tracée (2479), la file contenait exactement 24 événements, sa capacité. Le passage en
Overwrite (`consumer inactive`) ajoute exactement deux événements (`OPEN` et `MODE`), et le compteur indique
`dropped=2`. Une commande READ supplémentaire avant l'évacuation aurait ajouté d'autres pertes ; après
l'évacuation, ses événements seraient sortis, et rien d'autre n'est sorti jusqu'à la fin de capture. Le
raisonnement s'appuie sur le code ; les deux événements perdus ne sont pas observés.

## Limites

- L'ouverture réussie est un **démarrage au branchement**, pas une reprise réussie après STOP. Les différences
  de contexte empêchent d'attribuer l'issue à l'une d'elles.
- Réussite partielle : `dropped=24` et `EVENT_BUDGET_EXHAUSTED` ; les commandes 11 à 19 et leurs événements ne sont
  pas connus. On ne sait donc pas ce qui sépare sa dernière lecture d'en-tête du saut au secteur 78760.
- Les traces montrent les secteurs préparés par le firmware et l'issue des commandes, pas les octets sur le bus ni
  l'état interne du lecteur. **La cause de l'arrêt du lecteur n'est pas établie.**
- Une seule ouverture de chaque sorte. Aucune conclusion sur le VBR.
- Perturbation due à l'instrumentation : aucune ligne `OPEN_DIAG` émise pendant la lecture continue ni pendant
  l'ouverture infructueuse ; l'opérateur n'a pas signalé de perturbation, mais la question n'a pas été évaluée
  séparément. L'échec F04 existait déjà sans instrumentation (`0ff62a2`, cycle 4).
- Autres alertes : deux `WARN`, tous deux des compteurs de pertes du diagnostic. Aucun ZeroFill, récupération USB,
  `ERROR` ni plantage dans la capture ; aucune perte UART signalée par IDLab.
- Le jeton IDLab, collé dans une conversation et réutilisé, **doit être révoqué**.

## Preuves (`evidence/`)

- `uart-horodate.sanitized.log` : capture complète, dont 48 événements `OPEN_DIAG` et 128 lignes `OPEN_DIAG_RAW`
  (extraits du flux radio public), adresses réseau remplacées.
- `comparaison-secteurs.txt` : sortie de `../compare.py` sur ce journal.
- `livraison.log`, `livraison-tentative1-deconnectee.log`, `api-finale.txt`, `SHA256SUMS`.

Les journaux bruts non nettoyés et le script de livraison (qui contient l'identifiant matériel) ne sont pas publiés.

## État laissé

Candidat `670bb4b` sur la carte, Adroit sélectionnée (stations et luminosité inchangées à l'API), contrôle libéré.
Aucun autre redémarrage ni écriture, aucune modification du code, aucune fusion, aucune issue clôturée.
