# Konfigurationsdatei `/config/ts201.conf`

Zeilen `Schlüssel = Wert`, gegliedert in Abschnitte. Leere Zeilen und Zeilen mit
`#` am Anfang zählen nicht. Eine leere Datei ist gültig.

```ini
hostname = nas

[network]
# Kommentare nur auf eigenen Zeilen
mode = static
address = 192.168.1.20/24
gateway = 192.168.1.1
dns = 192.168.1.1 9.9.9.9

[ssh]
enabled = yes
key = ssh-ed25519 AAAA... marc

[user anna]
uid = 1000

[group familie]
members = anna

[share photos]
volume = 1
rw = @familie
```

| Abschnitt | Schlüssel | Werte | Vorgabe |
|---|---|---|---|
| (am Anfang) | `hostname` | Buchstaben, Ziffern, `-`; höchstens 63 | `ts201` |
| `[network]` | `mode` | `dhcp`, `static` | `dhcp` |
| | `address` | `a.b.c.d/1..32`, nötig bei `static` | bei `dhcp`: Rückfalladresse |
| | `gateway` | IPv4-Adresse, nötig bei `static` | bei `dhcp`: Rückfall-Gateway |
| | `dns` | IPv4-Adressen, mit Leerzeichen getrennt | bei `dhcp`: Rückfall-DNS, sonst keine |
| `[ssh]` | `enabled` | `yes`, `no` | `yes` |
| | `key` | `ssh-ed25519 …` oder `ssh-rsa …`, mehrfach möglich | keine |
| `[time]` | `zone` | Zone wie `Europe/Zurich` aus der Liste der Seite „System“ | `UTC` |
| `[time]` | `server` | Zeitserver (Name oder Adresse), mehrfach möglich | `pool.ntp.org` |
| `[user NAME]` | `uid` | 1000 bis 60000, eindeutig, nötig | |
| `[share NAME]` | `volume` | `1`, `2` | `1` |
| | `rw`, `ro` | Namen vorhandener Benutzer, `@name` für eine Gruppe | niemand |
| `[group NAME]` | `members` | Namen vorhandener Benutzer | keine |

Bei `mode = dhcp` gelten `address`, `gateway` und `dns` nur, solange kein
DHCP-Server antwortet. Fehlen sie, gelten die Werte des Images
([Bedienung](handbuch/Bedienung.md#netzwerk-und-rückfalladresse)).

Namen von Benutzern und Freigaben: Kleinbuchstabe, dann Kleinbuchstaben,
Ziffern, `_` oder `-`, höchstens 32 Zeichen. Gesperrt sind die Konten des
Systems (`root`, `nas`, `nobody` und weitere) und die Freigabenamen `root`,
`nas`, `global`, `homes`.

Eine Gruppe darf nicht wie ein Benutzer heissen. Rechte eines Benutzers und
seiner Gruppen addieren sich: Schreiben gewinnt vor Lesen.

Passwörter stehen nicht in dieser Datei.
