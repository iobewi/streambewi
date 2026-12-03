# #52 : trace MSC du premier PLAY, candidat classique `5b76bf6e`

**Réponse à la question du mandat : non, pendant la fenêtre capturée.** Au PLAY raté, après les cinq lectures audio
terminées, **aucun sixième `READ(10)` n'a atteint le point de réception MSC du firmware**. Capture complète,
`omitted=0`, huit commandes toutes `Completed`, aucune sans issue. (Troisième ligne du tableau du mandat.)

**STOP/PLAY : FAIL** (son non revenu). Un seul essai prévu ; la qualification des trois cycles reste distincte et le
candidat n'est pas qualifié.

## Candidat et livraison (heures UTC ; locale : +1 h)

- Source `5b76bf6ec6ac11c70efc58d80ef3fbaeec6de10a` (`qual/52-classic`, non publiée), `board-devkitc-1,qual`.
  Portage de `8afe289` sur `9bc884e8` ; `iobewi-usb-msc` et `iobewi-fat16` en `5e88224`.
- Application `2a0c905df59867e629740fbb7dd6a60ed4488462777e770a85f17d2af63fd253`, 1 365 856 octets, `0x50000`, fin
  arrondie exclue `0x19E000`. ELF `21c2aecbe3f547b7a5376b44911dd3f90afd77e3c5ebf9696a43f24b7c41771c`, pile réservée
  39 328 octets.
- Avant écriture : identité et table classique conformes ; application installée `2cd9cc91…6cf` conforme (empreinte
  complète). Relecture conforme, table inchangée, un seul `return_console` (17:34:44), un seul démarrage visible.
  Chargeur et configuration non relus (écriture limitée à l'application).
- Contrôle de 17:27:09 à 17:40:24. Adroit Jazz Underground.
- L'historique retenu avant livraison montre que la carte avait redémarré depuis l'essai précédent (cause inconnue,
  non commandé) : il ne permet pas de lever l'indétermination de cet essai-là.

## Déroulement

| Réception par le poste | Événement |
|---|---|
| 17:34:51 | disque USB présenté ; opérateur ensuite : « son ok » |
| 17:34:56 | 23 secteurs `Expired` remplacés par des zéros (312 à l'essai précédent) |
| 17:35:03 | premier bloc `msc-trace` (démarrage), `omitted=164`, attendu en lecture continue |
| 17:36:22 | « stop » reçu |
| 17:37:27 | demande de PLAY ; aucune capture ouverte pendant le STOP |
| 17:37:55 | lignes `qual-read` de la réouverture |
| 17:38:05 | bloc `msc-trace` du PLAY, complet |
| 17:38:08 | « le play ne fonctionne pas ! » |
| 17:39:58 | API : flux et USB prêts, « lecture : non » |
| 17:40:24 | fin de capture, environ 2 min 29 après les lignes de la réouverture |

**Heure de l'appui non notée par l'opérateur** : elle se situe avant la réception des lignes à 17:37:55 et après la
demande de 17:37:27. Les heures sont celles de réception.

## PLAY raté : `msc-trace` (heures firmware, depuis le début de la première commande)

| # | tag | LBA × blocs | début | fin | issue |
|---|---|---|---|---|---|
| 1 | 2880247806 | 259 × 1 | 0 ms | 8 | Completed |
| 2 | 2897025022 | 1 × 1 | 16 | 37 | Completed |
| 3 | 2913802238 | 259 × 1 | 56 | 67 | Completed |
| 4 | 2930579454 | 261 × 1 | 74 | 97 | Completed |
| 5 | 2947356670 | 261 × 1 | 99 | 113 | Completed |
| 6 | 2964133886 | 262 × 1 | 113 | 129 | Completed |
| 7 | 2980911102 | 263 × 1 | 129 | 150 | Completed |
| 8 | 2997688318 | 261 × 1 | 151 | 166 | Completed |

Figée 10 s après la commande 1, soit environ 9,8 s après la fin de la commande 8 : **aucune autre entrée,
`omitted=0`**.

Concordance avec `qual-read` (sans tag ; rapprochement par ordre, LBA et blocs) : huit lignes, mêmes LBA.
Lectures audio (4 à 8) : un secteur prêt chacune, `zero_fill=0`, `Completed` ; mappage neuf (origine 6386592),
validé par les commandes 4 à 7 ; la 8 est une relecture. `consumed=6388128`, soit l'origine + 1 536 octets.

Les tags des huit commandes se suivent sans saut (pas constant) : le lecteur n'a pas numéroté d'autre commande
entre elles.

## Au-delà de la fenêtre (déduction)

Après l'affichage, l'observateur réarme la capture ; d'après la bibliothèque, toute commande `READ(10)` arrivant plus
de 2 s après la précédente en ouvre une, affichée 10 s plus tard. **Aucun nouveau bloc ni aucune ligne `qual-read`**
n'est apparu jusqu'à la fin de la capture (17:40:24). On en déduit qu'aucun `READ(10)` n'a été reçu entre le
réarmement et environ 10 s avant la fin, au retard de console près.

## Comparaison avec le démarrage réussi

Mêmes cinq lectures audio (261, 261, 262, 263, 261), enchaînées en quelques millisecondes dans les deux cas. Au
démarrage, la commande suivante (LBA 1, la FAT) arrive **40 ms** après la fin de la cinquième, puis la lecture
continue. Au PLAY raté, rien. Ce démarrage n'est pas un PLAY réussi après STOP ; aucun n'a été obtenu ici.

## Ce que l'essai établit, et ses limites

**Établi pour ce PLAY** : le silence ne vient pas d'une commande `READ(10)` reçue et restée sans issue dans le
firmware, ni d'un refus de recalage, d'une annulation ou de secteurs à zéro sur les commandes reçues. L'échange
s'arrête après une cinquième lecture audio terminée (données et bilan USB envoyés, d'après la bibliothèque).

**Non établi** :
- **pourquoi** aucune commande suivante n'arrive : contenu servi, état interne du lecteur, rythme des échanges ou
  niveau USB ne sont pas départagés ;
- ce que le lecteur a émis sur le bus : la capture décrit ce que le firmware a reçu. Les autres commandes SCSI ne
  sont pas tracées ici ;
- l'effet de l'instrumentation : `qual-read` est écrit immédiatement sur la console. L'échec avait déjà été observé
  sans ces traces (`1a81ad53`, sans `qual-read`).

Le correctif de suivi après un saut (`ca2dd8c`) n'a pas eu ce cas à traiter à ce PLAY.

## Mémoire

Relevés de la sonde sur cet essai court : **pic de pile 23 728 octets** (limite 31 136), marge minimale 15 600 sur
39 328, motif non épuisé. Tas : minimum libre total 16 828 octets (18 528 aux essais précédents). Ces valeurs ne
couvrent pas une campagne complète.

## Preuves

`evidence/` : console nettoyée, livraison, horodatages, API à l'échec, build, `SHA256SUMS`.
`portage-patches/`, `banc-observateur-hors-carte.txt` (sortie du banc temporaire exécuté avant livraison).

## État laissé

`5b76bf6e` sur la carte, contrôle libéré. Aucun autre redémarrage, flash, changement de configuration, publication,
fusion ou clôture. **État affiché, compteur du Metronic et LED à l'échec : à compléter par l'opérateur.** Jeton à
révoquer.
