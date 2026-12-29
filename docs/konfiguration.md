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

[share photos]
volume = 1
rw = anna
```

| Abschnitt | Schlüssel | Werte | Vorgabe |
|---|---|---|---|
| (am Anfang) | `hostname` | Buchstaben, Ziffern, `-`; höchstens 63 | `ts201` |
| `[network]` | `mode` | `dhcp`, `static` | `dhcp` |
| | `address` | `a.b.c.d/1..32`, nötig bei `static` | |
| | `gateway` | IPv4-Adresse, nötig bei `static` | |
| | `dns` | IPv4-Adressen, mit Leerzeichen getrennt | keine |
| `[ssh]` | `enabled` | `yes`, `no` | `yes` |
| | `key` | `ssh-ed25519 …` oder `ssh-rsa …`, mehrfach möglich | keine |
| `[user NAME]` | `uid` | 1000 bis 60000, eindeutig, nötig | |
| `[share NAME]` | `volume` | `1`, `2` | `1` |
| | `rw`, `ro` | Namen vorhandener Benutzer | niemand |

Namen von Benutzern und Freigaben: Kleinbuchstabe, dann Kleinbuchstaben,
Ziffern, `_` oder `-`, höchstens 32 Zeichen. Gesperrt sind die Konten des
Systems (`root`, `nas`, `nobody` und weitere) und die Freigabenamen `root`,
`nas`, `global`, `homes`.

Passwörter stehen nicht in dieser Datei.
