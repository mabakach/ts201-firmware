# Fehlersuche

## Bau

| Meldung oder Symptom | Ursache, Abhilfe |
|---|---|
| `not enough memory in podman VM` | VM auf mindestens 8 GB stellen |
| Option fehlt nach dem Bau | Abhängigkeit nicht erfüllt, oder `linux-reconfigure` vergessen |
| Alles wird neu gebaut | Volume `ts201-output` wurde gelöscht (`podman volume prune`) |
| `No such file` direkt nach dem Ändern einer Datei auf dem Mac | gemeinsames Dateisystem der VM hinkt nach; kurz warten, wiederholen |
| Entferntes Paket ist noch im Image | `./build.sh clean` und neu bauen |

Der freie Platz auf dem Mac wächst nicht, wenn man Volumes löscht: die Datei der Podman-VM schrumpft nicht.

## Gerät

| Symptom | Vorgehen |
|---|---|
| Keine Ausgabe auf der Konsole | TX/RX tauschen, 3,3 V, 115200 8N1 prüfen |
| Übertragung bricht ab | `loadb` erneut |
| Kernel startet nicht oder hängt | Aus und ein; die QNAP-Firmware startet wieder, solange nichts ins Flash geschrieben wurde |
| Neustart in Schleife mit `Bad Magic Number` | System ist schon ersetzt, `bootcmd` oder Kernel noch nicht; [Installation](Installation.md#ins-flash-schreiben) zu Ende führen |
| Gerät startet ohne Meldung neu, wenn etwas `/dev/ttyS1` öffnet | nicht öffnen, siehe [Treiber](../hardware/ts201-treiber.md#mikrocontroller) |

## System

| Symptom | Vorgehen |
|---|---|
| Update: „Nicht angenommen“ oder Meldung zur Datei | Datei neu bauen oder neu übertragen; es wurde nichts geschrieben |
| Update: LED bleibt rot, kein Neustart | **nicht ausschalten**; serielle Konsole anschliessen und die Meldung lesen, dann [neu schreiben](../hardware/ts201-wiederherstellung.md) |
| `Ein Update läuft bereits` | läuft wirklich keines mehr, neu starten |
| Warnung `no configuration storage` | `/config` liegt im RAM; Einstellungen gehen beim Ausschalten verloren |
| Freigabe fehlt | Meldungen von `ts201-web apply` lesen |
| Passwort der Weboberfläche vergessen oder abgelehnt | [Weboberfläche](Bedienung.md#weboberfläche) |
| Oberfläche meldet „Die Platten antworten nicht“ | eine Platte hängt; später neu laden, `dmesg` prüfen |
| SMB meldet `NT_STATUS_ACCESS_DENIED` beim Verbinden | Freigabe wird nicht angeboten, oder Benutzer hat keine Rechte |
| Grosser Kopiervorgang bricht mit Zeitüberschreitung ab | in QEMU bekannt, siehe [Tests](Tests.md); wiederholen |
| Volume fehlt nach dem Start | `ts201-web storage list`, `cat /proc/mdstat`, `dmesg` |
