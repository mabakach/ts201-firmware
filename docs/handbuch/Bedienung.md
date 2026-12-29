# Bedienung

Eine Weboberfläche gibt es noch nicht. Konfiguriert wird per SSH.

## Platten

    ts201-web storage list
    ts201-web storage create --mode raid1 --erase sda sdb
    ts201-web storage create --mode raid0 --erase sda sdb
    ts201-web storage create --mode single --erase sda sdb
    ts201-web storage replace --erase 1 sdb
    ts201-web storage destroy --erase 1

- Ohne `--erase` wird nichts verändert.
- Volumes heissen `vol1`, `vol2` und liegen unter `/data/vol1`, `/data/vol2`.
- Beim Start werden nur selbst angelegte Volumes eingehängt. Platten mit fremden Daten erscheinen als `foreign` und bleiben unberührt.
- `replace` braucht ein `degraded` RAID 1 und eine mindestens gleich grosse Platte.

## Zustand prüfen

    ts201-web storage status

Zeigt je Volume `clean`, `degraded` oder `resync N%` und je Platte den SMART-Zustand `passed`, `failed` oder `unknown`. Exit 1, wenn ein Volume nicht `clean` ist oder eine Platte `failed` meldet. Ausfälle in einem RAID 1 stehen zusätzlich im Systemprotokoll (`grep mdadm /var/log/messages`). Eine Benachrichtigung per E-Mail gibt es nicht; das Protokoll liegt im RAM und ist nach einem Neustart leer.

`incomplete` bedeutet: Ein RAID dieses Systems hat kein Dateisystem (`create` wurde unterbrochen) oder kann nicht starten (RAID 0 mit fehlender Platte). Das Volume lässt sich nur noch mit `destroy` entfernen. Fehlt bei einem RAID 0 nur vorübergehend eine Platte, hilft es, sie wieder einzusetzen und neu zu starten.

Nicht erkannt wird eine einzelne Platte, die beim Start fehlt: das Volume erscheint dann gar nicht.

Tragen zwei Volumes denselben Namen, zum Beispiel weil eine ausgebaute Platte wieder eingesetzt wurde, verweigert `destroy` die Arbeit. Dann eine der Platten entfernen und neu starten.

Exit-Code: 0 erledigt, 1 fehlgeschlagen, 2 ungültiger Aufruf, 3 Platte in Benutzung oder ungeeignet.

## Benutzer und Freigaben

`/config/ts201.conf` bearbeiten:

```ini
hostname = nas

[network]
mode = dhcp

[ssh]
enabled = yes
key = ssh-ed25519 AAAA... ich

[user anna]
uid = 1000

[share photos]
volume = 1
rw = anna
```

Dann anwenden und das Passwort setzen:

    ts201-web apply
    echo 'geheim' | ts201-web passwd anna

(`echo` landet in der Shell-History; lieber `read -rs p; echo "$p" | ts201-web passwd anna`.)

Alle Schlüssel und Werte: [docs/konfiguration.md](../konfiguration.md).

- Eine Freigabe ohne Benutzer oder auf einem fehlenden Volume wird nicht angeboten; `apply` meldet das.
- Ist die Datei fehlerhaft, ändert `apply` nichts. Beim Start gilt dann die letzte gute Datei (`/config/ts201.conf.good`), sonst DHCP und SSH.
- Zusätzliche SSH-Schlüssel in `/config/ssh/authorized_keys` bleiben gültig, bis man sie dort entfernt.
- Bei geänderten Netzwerkeinstellungen startet `apply` das Netz neu.

Zugriff vom Mac: `smb://<IP>/photos`. Unterstützt wird SMB 2.10 und neuer.
