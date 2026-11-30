# Ouvertures MSC abandonnées dans les premiers 4 Kio (F02, F04) — analyse

Analyse sur traces et code existants. Aucun accès au banc, aucune modification du firmware, aucune solution
choisie. Code lu : `main` `ea1ea94` (`stream_policy.rs`, `stream.rs`, `usb.rs`) et `RollingStream` à `3e6c8b6`.

## 1. Synthèse

1. **Dans les traces détaillées de #47, un abandon se voit très vite** : sur les ouvertures reconnues, celles qui
   continuent dépassent 4 Kio en 129 à 323 ms après la première lecture de tête ; celles qui échouent n'ont plus de
   lecture après 16 à 84 ms, avec 512 octets ou 1,5 Kio lus.
2. **Dans les traces observées, le périphérique ne reçoit aucune commande STOP ou PAUSE.** Aucune garantie absolue ne peut distinguer un abandon d'un arrêt
   voulu.
3. **Le « nouvel essai » renouvelle peu le contenu** : environ 16 à 20 Kio par ouverture abandonnée, pris dans un
   flux qui peut dater de plusieurs minutes.
4. **La différence entre F02 et F04 reste indéterminée.**
5. **Indice, non démontré** : à contenu identique, aucune réouverture observée n'a réussi ; à origine déplacée, 5 sur 6.
6. Aucune récupération actuelle ne peut agir sans réouverture par le lecteur.

## 2. Comparaison avec les échecs de #47

Sources : captures de #47 au commit `528859c`, résultats de caractérisation au commit `3cb948f`. Extraction des
ouvertures `259, 1, 259, 261` : [`opens.py`](opens.py), sortie [`opens-47.txt`](opens-47.txt). Cette extraction ne
couvre que les ouvertures suivant ce motif.

| Capture | Ouvertures au motif | Poursuivies au-delà de 4 Kio | Abandonnées |
|---|---|---|---|
| candidat 1 | 13 | 6 | 7 (dont 6 d'un même épisode bloqué) |
| candidat 2 | 23 | 21 | 2 |
| candidat 3 instrumenté | 23 | 23 | 0 |

| Cas | Firmware | Station | Lu avant l'arrêt | Origine alignée sur une trame |
|---|---|---|---|---|
| #47 M6 et complément MP3 | sans #48 | CBR | LBA 261 (512 o) | non |
| #47 candidat 1 | #48 initial | CBR | 261, ou 261–263 | non |
| #47 candidat 2 | R1-P1 | CBR | 261 | non |
| #49 F02 (redémarrage) | candidat 3 nominal | VBR | au plus 4 Kio ; LBA inconnus | oui, par construction |
| #49 F04 (STOP) | candidat 3 nominal | VBR | au plus 4 Kio par ouverture ; LBA inconnus | oui, par construction |

- Les refus existent **en CBR et sur le flux VBR**, avec et sans alignement de trame. Le VBR n'est pas une cause
  démontrée ; l'alignement ne suffit pas à empêcher le refus.
- Complément MP3 de #47 : aucune anomalie des 512 octets servis ne distinguait le refus d'ouvertures acceptées ;
  résultat global INDÉTERMINÉ.
- F02 et F04 viennent du firmware nominal : « au plus 4 Kio » vient du déclenchement de `retry_head()`, pas d'une
  observation des lectures. Leur ressemblance avec les cas de #47 est probable, non vérifiée.

## 3. Mécanismes actuels

### 3.1 Reconnaissance d'une ouverture (`usb.rs`, `OpenProbe`)

Quatre lectures consécutives : répertoire (259), FAT (1), répertoire (259), tête (261). Toute autre lecture remet
la reconnaissance à zéro. Le nouvel essai n'est tenté qu'à la lecture de 261, et seulement après 2 s sans lecture du
fichier. Rien n'est tenté sans commande du lecteur.

### 3.2 Conditions de `retry_head()` (`stream_policy.rs`)

Toutes requises : politique active et **`shift == 0`** ; position lue la plus haute, depuis l'origine effective,
dans `]0 ; 4096]` ; nouvelle origine au moins 512 octets plus loin que l'actuelle.

- **Angle mort** : après un REBASE de reprise à un offset mémorisé (`shift > 0`, vu deux fois en F06), un abandon
  ne pourrait pas être retenté par ce chemin. Non observé.
- Si le producteur n'a pas avancé (flux interrompu), pas de nouvel essai : mêmes octets.

### 3.3 Progression effective de l'origine

D'après le code : après une ouverture, le producteur ne peut pas dépasser la position lue de plus de 80 Kio, et l'origine est placée
64 Kio derrière l'écrit. Après un abandon, il reste donc **16 Kio, plus au plus 4 Kio lus** : la fenêtre se remplit,
puis le drain jette le flux sans la faire avancer. Chaque nouvel essai déplace l'origine d'environ autant, soit près
de 0,5 s de son en VBR à 262 kbit/s ou 1 s en CBR.

Les chiffres journalisés concordent :

| | Avance de l'écrit | Âge du contenu proposé au nouvel essai |
|---|---|---|
| F02 | 102 816 → ~119 712 (≈ 16,5 Kio) depuis l'ouverture de session | en partie capté au démarrage, ~5 min 30 plus tôt |
| F04, deux essais | 47 183 616 → 47 218 944 (+35 328 o, ≈ 17 Kio par essai) | au 3e PLAY, de l'ordre de 25 à 30 Kio en tête dataient du STOP, ~3 min 45 plus tôt (estimation à partir des relevés) |

Conséquences : « REBASE on explicit head retry » **ne signifie pas son récent** ; deux essais successifs offrent des
fenêtres qui se recouvrent largement. De même, la première ouverture après un STOP part 64 Kio derrière l'écrit figé au moment du STOP (F04 : 47 183 616 → origine
47 118 080), avant de rejoindre le direct.

### 3.4 Sélection de l'origine MP3

Première frontière de trame dans les 4 Kio suivant l'origine, avec préférence pour `main_data_begin == 0`. **Aucune
trame de ce type dans les extraits des deux stations** (3 056 en VBR, 836 en CBR) : sur un tel contenu la préférence
est sans effet, et toute ouverture commence par une trame qui référence des octets non servis. C'est vrai des
ouvertures réussies comme des échecs : cela ne les distingue pas.

### 3.5 Raccords et bit reservoir

Après un drain, au plus 8 trames dépendantes sont écartées, puis la suivante est acceptée. Le raccord se trouve à
64 Kio au moins de l'origine d'une ouverture : **il n'a pas pu être lu par une ouverture arrêtée avant 4 Kio**. Il
est écarté comme cause de ces abandons, pas des arrêts plus tardifs (anomalie Q47-11 du candidat 2).

### 3.6 Récupération USB actuelle

Déclenchée seulement par une lecture **en attente** avec un producteur silencieux depuis 2 s, et de la place pour un
prébuffer. Après un abandon, aucune lecture n'est en attente : **elle ne se déclenche jamais**. Elle conserve en
outre la session (`hold_session`) ; telle quelle, elle ne garantirait pas un contenu différent.

## 4. Ce qui distingue les situations

Observable par le périphérique : les READ(10) (adresses, instants) et les événements du bus. Dans les traces
instrumentées de #47, les autres commandes SCSI n'apparaissent que dans les 3 s suivant un reset ou une
configuration du bus : **aucune pendant les arrêts, STOP ou PAUSE**. Le firmware nominal ne journalise ni READ(10) ni bus.

| Situation | Pendant l'arrêt | Position dans la session | À la reprise |
|---|---|---|---|
| Abandon après redémarrage | silence | session neuve, tête seule (≤ 4 Kio) | motif d'ouverture au PLAY |
| Abandon après PLAY | silence | ouverture neuve, tête seule | motif d'ouverture |
| STOP volontaire en lecture établie | silence | bien au-delà de 4 Kio | motif d'ouverture |
| PAUSE en lecture établie | silence | bien au-delà de 4 Kio | adresse suivante |
| Arrêt spontané en lecture établie | silence | bien au-delà de 4 Kio | non caractérisé |

- **STOP, PAUSE et arrêt spontané établis sont indiscernables au moment du silence.** Le geste ne se devine
  qu'après coup, s'il y a une reprise.
- **Un abandon en tête se distingue d'un arrêt en lecture établie par la position.** Les ouvertures poursuivies
  dépassent 4 Kio en moins d'un tiers de seconde.
- **Limite** : un STOP ou une PAUSE dans ce tiers de seconde, s'il interrompt le lecteur avant 4 Kio, laisserait la
  même signature. Ce n'est pas testé. Un lecteur qui lirait la tête sans intention de jouer (mise sous tension,
  changement de source, navigation) produirait aussi cette signature : non observé, non exclu.
- Le motif historique de #33 (16 secteurs, soit 8 Kio, puis FAT et silence) **dépasse 4 Kio** : un critère limité à
  la tête ne le couvrirait pas.

## 5. Pourquoi F02 reprend au premier nouvel essai, et pas F04

| Nouvel essai observé | Contexte | Délai depuis l'ouverture précédente | Suite |
|---|---|---|---|
| #47 candidat 1 | STOP | 50 s | reprise |
| #47 candidat 2 (a) | STOP | 20 s | reprise |
| #47 candidat 2 (b) | STOP | 11 s | reprise |
| #49 F02 | redémarrage | ~5 min 30 | reprise |
| #49 F04 (a) | STOP | 11 s | **échec** |
| #49 F04 (b) | STOP | 2 min 33 | reprise |

**Indéterminé.** F02 et F04(a) déplacent l'origine d'autant, avec un contenu ancien dans les deux cas. Les délais
diffèrent, mais une reprise à 11 s a déjà réussi : aucun seuil n'est étayé. Les octets servis et les adresses lues
par F02 et F04 n'ont pas été capturés.

**Indice sur le contenu.** Réouvertures à contenu identique : **0 reprise sur 6** (5 dans l'épisode bloqué du
candidat 1, espacées de 0,4 à 159 s ; 1 en M6). À origine déplacée : **5 reprises sur 6**. Cela suggère que la
décision du lecteur dépend des octets servis, et que l'attente seule n'a pas suffi dans ces cas. Ce n'est pas une
preuve : comparaison non contrôlée, cinq des six cas identiques viennent d'un seul épisode, et rien n'identifie la
propriété des octets en cause.

## 6. Options de conception

Aucune n'est choisie ni implémentée.

### Pistes écartées, avec le motif

| Piste | Motif |
|---|---|
| Signaler un changement de support par SCSI (sans détachement) | le lecteur n'envoie aucune commande pendant les arrêts observés : rien ne porterait le signal |
| Préférer une meilleure trame d'origine | aucune trame sans réservoir dans les extraits des deux stations |
| En-tête, trames ou silence fabriqués | aucune preuve d'utilité ; contraire au principe de ne pas fabriquer d'audio |
| Attendre un prébuffer neuf en bloquant la lecture d'ouverture | une attente d'environ 3 s a provoqué des resets du bus (#31) |

### A. Ne rien changer, documenter « appuyer de nouveau sur PLAY »

- **Avantages** : aucun risque nouveau, jamais de reprise intempestive.
- **Limites** : ne satisfait pas l'exigence de reprise fiable ; F04 a demandé 3 PLAY, F02 une action après redémarrage.

### B. Libérer la fenêtre d'une ouverture abandonnée (sans USB)

Après un abandon (tête seule, puis silence), laisser la fenêtre suivre le direct au lieu de la figer ; fixer
l'origine à l'ouverture suivante.
- **Avantages** : changement limité au produit ; chaque réouverture offre un début récent et disjoint des précédents ;
  une PAUSE en lecture établie n'est pas concernée ; aucune reprise sans geste.
- **Limites** : **ne reprend pas seul** (F02 reste sans son jusqu'à un PLAY) ; gain sur le refus non démontré.
- **Risques** : une simple relecture de la tête après le délai rendrait d'autres octets (la correspondance stable
  est relâchée pour ces sessions) ; l'effet d'une fenêtre qui avance pendant que le lecteur garde des octets en
  mémoire n'est pas connu.

### C. Ré-énumération USB bornée après un abandon en tête

Déclencheur : tête seule (0 < lu ≤ 4 Kio) puis silence prolongé (par exemple 5 s, très au-delà des 323 ms
observés), flux sain ; détacher puis représenter le disque avec une session et un contenu neufs. Nombre d'essais
borné par épisode, réarmé seulement après une lecture établie.
- **C1** : seulement pour la première session après le démarrage (couvre F02, pas F04). **C2** : toute ouverture
  abandonnée (couvre F02 et F04).
- **Avantages** : seule piste examinée qui peut agir sans geste. Éléments favorables : les changements de station
  ré-énumèrent et le lecteur relit seul (F06, #47) ; #31 décrit une sortie de blocage par changement de station ;
  un débranchement a débloqué le candidat 1. C1 réduit fortement l'exposition à un STOP volontaire.
- **Limites** : jamais essayée par le périphérique après un abandon de ce type ; une ré-énumération peut elle-même
  finir en abandon (F02 suivait un redémarrage, qui n'est pas identique à un rattachement) ; ne couvre ni le motif
  de 8 Kio de #33 ni un abandon avec `shift > 0` sans adapter le critère.
- **Risques** : **reprise intempestive** si le critère se déclenche sur un arrêt voulu. Une ré-énumération relance la
  lecture même après une PAUSE (observé lors de changements de station) ; après un STOP, son effet n'a pas été
  isolé. Absence d'énumération (`NO-ENUM`, rare, historique). Boucle de rattachements si la borne est mal réarmée.
- **Condition** : le mécanisme actuel de famine conserve la session ; C doit au contraire la terminer, sinon les
  mêmes octets peuvent être resservis. C va donc de pair avec le renouvellement de B.

### D. B d'abord, C ensuite si nécessaire

- **Avantages** : sépare l'effet du contenu et celui de la ré-énumération ; B est le moins risqué.
- **Limites** : deux cycles de développement et de qualification ; avec la fréquence observée, l'effet de B seul sera
  difficile à mesurer ; l'exigence de reprise sans geste ne serait pas satisfaite par la première étape.

### Comparaison

| | A | B | C1 | C2 |
|---|---|---|---|---|
| Reprise sans geste après redémarrage (F02) | non | non | possible | possible |
| Reprise sans geste après STOP puis PLAY (F04) | non | non | non | possible |
| Contenu renouvelé | non (~17 Kio) | oui | si associé à B | si associé à B |
| Risque de relance après arrêt voulu | aucun | aucun | faible, non nul | plus élevé, non quantifié |
| Preuve d'efficacité | — | indice seulement | indices indirects | indices indirects |

**Limite à accepter explicitement** : avec les informations disponibles à un périphérique MSC, un critère comme
« tête seule puis silence » reste une **heuristique**. Il ne garantit pas qu'aucun arrêt voulu ne sera relancé.

## 7. Preuves manquantes et expérience minimale

Aucune expérience n'est nécessaire pour choisir A ou B. La cause du refus resterait inconnue : la chercher dans les
octets demanderait une image instrumentée avec capture du contenu, pour un abandon intermittent ; ce n'est pas
proposé.

**Si C est envisagé**, une seule question est à trancher avant de le concevoir : *un arrêt voulu peut-il laisser la
signature « tête seule » ?*

- Sans flashage, firmware actuel, lecture de console, sous autorisation distincte.
- (a) Cinq fois : PLAY puis STOP aussitôt, attendre 5 s, PLAY. (b) Une fois chacune, les situations d'usage où le
  lecteur accède à la clé sans que l'utilisateur demande la lecture (mise sous tension, changement de source,
  navigation), à définir avec l'opérateur.
- Lecture : `REBASE on explicit head retry` à l'ouverture suivante signifie que la session précédente s'était
  limitée à la tête.
- **Portée** : un positif montre qu'une signature « tête seule » peut suivre un geste, sans distinguer à coup sûr un
  abandon spontané survenu au même moment. Un négatif ne prouve pas l'impossibilité : un geste humain peut être trop
  lent pour la fenêtre d'environ 0,3 s.

L'efficacité de C ne peut pas être mesurée à la demande, l'abandon étant intermittent. En usage courant, un
changement de station effectué sur un blocage spontané, avant tout PLAY, apporterait un indice sans nouveau code
(modification de configuration à autoriser).
