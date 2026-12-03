# #52 : campagne sur le candidat classique `1a81ad53`

**Conclusion : candidat NON QUALIFIÉ.** Le critère principal (retour audible au premier PLAY après 60 s de STOP, sur
trois cycles) échoue au cycle 2. La campagne a été arrêtée.

Ce résultat porte sur le candidat classique. La qualification de l'image OTA exacte de la PR #53 reste distincte.

## Résultats

| Essai | Résultat | Base |
|---|---|---|
| Son sous 10 s après présentation du disque | **NON CONCLUANT** | voir « Démarrage » |
| 5 min sans coupure audible | **PASS** | opérateur : « le son joue toujours, sans coupure », puis STOP après la fenêtre |
| STOP/PLAY cycle 1 | **PASS** | « ok » (son en moins de 10 s et stable, selon la consigne) |
| STOP/PLAY cycle 2 | **FAIL** | « non » |
| STOP/PLAY cycle 3 | NON EXÉCUTÉ | |
| PAUSE 60 s puis PLAY | NON EXÉCUTÉ | |
| Coupure réseau, détachement, rattachement après 64 Kio frais, son sous 30 s | NON EXÉCUTÉ | méthode non convenue : campagne arrêtée avant |
| Marge de pile principale ≥ 8 Kio | **PASS sur la partie exécutée** | minimum 11 952 octets ; campagne partielle |

## Candidat et identité

- Source `1a81ad53112f35f4222f7362f0b8dac027b24d24` (branche locale `qual/52-classic`, non publiée), profil
  `board-devkitc-1,qual`. Portage de la logique audio et USB de `9e423116` sur `0ff62a2` ; tas ramené de 80 à
  68 Kio. Écarts de logique avec `9e423116` : imports et visibilité. Correctifs : `portage-patches/`.
- Application : `2e0d4bfcbc7d49f758e547e00b7bc4fae943894f8db2136b469524688be233cc`, 1 360 560 octets, `0x50000`,
  fin arrondie exclue `0x19D000`.
- ELF : `8fc6535b5bc63f58083a09513d8461ff8031ea6cdb24221132597691c00e06f4`. Pile réservée : 40 048 octets
  (minimum au démarrage 36 864).
- Contrôles locaux : 182/182 tests hôte, formatage, Clippy, contrôles JS, 7 compilations ESP32-S3. Aucune CI GitHub.
  Rust ESP 1.97.0 et espflash 4.7.0 (la CI utilisait d'autres versions).
- Banc : `board_1`, Metronic 477144, Adroit Jazz Underground (HTTPS), station 3.

**L'identité du firmware livré repose sur la relecture de la flash.** Le journal de démarrage ne donne pas le SHA.

## Livraison (heures UTC ; heure locale : +1 h)

| Heure | Étape |
|---|---|
| 15:40:49 | contrôle ; console ouverte avant livraison (historique 5 386 octets, 20 s en direct sans ligne) |
| 15:41:10 | chargeur : identité conforme ; table classique identique à la référence |
| 15:43:05 | application installée = `176b93c2…8993` (empreinte complète conforme) ; écriture |
| 15:46:15 à 15:48:16 | écriture terminée ; relecture conforme ; table inchangée |
| 15:48:16 | unique retour au démarrage normal (`return_console`) ; un seul démarrage visible |
| 16:03:41 | fin de capture, contrôle libéré |

Seules la table de partitions et l'application ont été relues. Le chargeur et la configuration n'ont pas été relus :
leur préservation repose sur le plan d'écriture, limité à `0x50000`–`0x19D000`. Les stations et la luminosité sont
inchangées à l'API.

## Démarrage

- Le lecteur s'était arrêté de lui-même pendant l'installation (carte en chargeur).
- 15:48:24 : disque présenté et énuméré. 22 lectures jusqu'au LBA 263 (début du fichier), puis plus de progression
  (`consumed=261024` figé).
- L'opérateur a rallumé le lecteur ; réinitialisation USB et reconnexion à 15:50:31–38 (concordant avec ce geste).
  « Après avoir rallumé le lecteur le son a démarré seul. »
- Classement NON CONCLUANT : le lecteur n'était pas dans l'état prévu à la première présentation, et le délai après
  la seconde n'a pas été observé. La première ouverture abandonnée reste un fait relevé.

## Lecture continue

Fenêtre comptée à partir de 15:51:14 (lecture soutenue visible), jusqu'à au moins 15:56:20. Aucun `WARN`, ZeroFill,
récupération USB ni redémarrage.

## STOP/PLAY

| | Cycle 1 | Cycle 2 |
|---|---|---|
| STOP (consigne puis réponse), attente avant demande de PLAY | au moins 60 s | au moins 60 s |
| Après PLAY | son ; lectures MSC en progression (jusqu'à 7 680 commandes au relevé de 15:59:49) | pas de son |
| `consumed` | avance à 19024248, puis reste figé **alors que le son continue** | avance à 24995064, puis reste figé ; flux en avance |

## État au moment de l'échec, avant toute récupération

- Console jusqu'à 16:03:18 : aucun `WARN`, `ERROR`, plantage, récupération USB ni redémarrage ; après le PLAY, aucune
  nouvelle ligne de progression MSC (une ligne toutes les 256 commandes : moins de 256 commandes depuis la dernière).
- API à 16:03:24 : Wi-Fi connecté, flux et USB prêts, **lecture : non**.
- État du Metronic (affichage, compteur) : **à compléter par l'opérateur**.

## Extraits (heures de réception, UTC)

```
15:48:24 usb: enabling MSC for Metronic
15:49:36 stream: live=2296992 consumed=261024
15:50:31 msc: session end reads=22 blocks=22 bytes=11264 lba=0..263
15:56:39 stream: live=15858912 consumed=4725792
15:58:23 stream: live=19608984 consumed=19024248
16:01:23 stream: live=23408088 consumed=19024248
16:01:23 stream: live=25331064 consumed=24995064
16:02:23 stream: live=27262296 consumed=24995064
```

Les lignes arrivent parfois groupées avec près d'une minute de retard : ces heures ne datent pas les appuis. Journal
complet : `evidence/uart-campagne-horodate.sanitized.log`.

## Mémoire (sonde `qual`, 30 relevés, 15:48:47 à 16:03:18)

| Mesure | Valeur |
|---|---|
| Pile principale réservée / maximum utilisé | 40 048 / 28 096 octets |
| **Marge minimale** | **11 952 octets** (seuil 8 192) |
| Motif de sondage | jamais signalé épuisé |
| Tas total / maximum utilisé / **minimum libre** | 143 376 / 124 848 / **18 528 octets** |
| Région 0 du tas (69 632 octets) | libre le plus bas relevé : **120 octets** |
| Région 1 du tas (73 744 octets) | libre le plus bas relevé : 37 820 octets |

La sonde couvre la pile principale, pas les piles des tâches radio (dans le tas). Les écritures de configuration, la
coupure réseau et la fin de campagne n'ont pas été exercées : ces marges ne les couvrent pas.

## Limites

- **La cause de l'échec n'est pas établie.** Ce candidat n'a ni `msc-trace` ni `opening-diag` : les séquences de
  lectures, les offsets et l'origine des ouvertures ne sont pas tracés. La comparaison commande par commande avec les
  traces de `670bb4b` n'est donc pas possible.
- **`consumed` figé n'indique pas le silence** : c'était aussi le cas pendant une lecture audible (démarrage et cycle 1).
  D'après le code, il n'avance que pour les lectures reconnues comme début ou continuation. Si des lectures audibles
  ne sont pas reconnues, la logique de reprise qui s'appuie sur cette reconnaissance pourrait aussi en être affectée :
  **hypothèse non vérifiée**.
- Une seule exécution, 2 cycles STOP : aucune comparaison de taux avec les campagnes précédentes.
- Les résultats audio sont ceux déclarés par l'opérateur.

## État laissé

`1a81ad53` sur la carte, contrôle libéré. Aucun autre redémarrage, flash, effacement ou changement de configuration.
Rien n'est publié, fusionné ni clôturé. Le jeton collé dans la conversation est à révoquer.
