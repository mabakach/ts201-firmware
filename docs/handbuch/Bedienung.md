# Bedienung

Konfiguriert wird in der [Weboberfläche](#weboberfläche) oder per SSH. Die Oberfläche schreibt `/config/ts201.conf` neu; Kommentare, die von Hand darin stehen, gehen dabei verloren.

## Platten

> Am Gerät geprüft: Platten erkennen, SMART, RAID 1 anlegen. RAID 0, einzelne Platten und Ersetzen nur in QEMU.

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

## Netzwerk und Rückfalladresse

> DHCP und mDNS sind am Gerät geprüft, die Rückfalladresse und die feste Adresse nur in QEMU.

Vorgabe ist DHCP, der Hostname ist `ts201`. Bekommt das Gerät keine Adresse, fragt es weiter und gilt so lange:

| Einstellung | Wert |
|---|---|
| Adresse | `192.168.1.50/24` |
| Gateway | `192.168.1.1` |
| DNS | `192.168.1.1 9.9.9.9` |

Die Werte lassen sich beim Image-Build ändern. Dazu `local/network.conf` anlegen (nicht im Git), danach neu bauen:

```sh
TS201_FALLBACK_ADDRESS=192.168.5.50/24
TS201_FALLBACK_GATEWAY=192.168.5.1
TS201_FALLBACK_DNS="192.168.5.1 9.9.9.9"
```

Ist die Rückfalladresse schon vergeben, übernimmt das Gerät sie nicht und schreibt `fallback address in use` ins Protokoll. Für ein einzelnes Gerät lassen sich die Werte auch in `/config/ts201.conf` ändern ([Konfiguration](../konfiguration.md)).

**Die Vorgabe passt nur zum Netz `192.168.1.0/24`.** Wer ein anderes Netz hat, ändert sie nach der ersten Anmeldung. Vor der Installation prüfen:

- Die Adresse ist frei und liegt ausserhalb des DHCP-Bereichs des Routers.
- Die Adresse ist im Router oder in der eigenen Liste als fest vergeben eingetragen.

In einem anderen Netz ist das Gerät unter der Rückfalladresse nicht erreichbar. Dann hilft die [serielle Konsole](Serielle-Konsole.md).

## Im Netz finden

Das Gerät meldet sich per mDNS als `<hostname>.local`, ab Werk `ts201.local`, auch mit der Rückfalladresse. Angekündigt sind SMB, HTTPS und, solange eingeschaltet, SSH:

    ssh root@ts201.local
    smb://ts201.local

## Weboberfläche

`https://ts201.local` (oder die Adresse des Geräts). Das Zertifikat stellt das Gerät selbst aus; der Browser warnt beim ersten Besuch. Beim ersten Besuch wird ein Passwort vergeben, mindestens 8 Zeichen. Nach 30 Minuten ohne Aktivität gilt die Anmeldung nicht mehr.

Passwort vergessen: per SSH oder über die [serielle Konsole](Serielle-Konsole.md) anmelden und `rm /config/web/password` ausführen. Der nächste Besuch richtet ein neues ein. SSH geht nur, wenn vorher ein Schlüssel hinterlegt wurde; sonst bleibt nur die serielle Konsole, also das geöffnete Gerät. Darum am besten gleich nach der Einrichtung unter „System“ einen Schlüssel hinterlegen.

Die Oberfläche spricht Deutsch und Englisch. Ohne Wahl gilt die Sprache des Browsers, sonst Englisch; der Umschalter in der Kopfzeile gilt je Browser (Cookie). Meldungen von `mdadm` und anderen Programmen bleiben englisch. Eine weitere Sprache ist eine Datei `web/lang/<Kürzel>.properties` mit allen Schlüsseln, danach neu bauen.

Die Startseite zeigt je Bereich eine Karte mit dem Stand: Adresse und Link, Benutzer und Gruppen, Freigaben, Belegung und Zustand der Platten, Arbeitsspeicher, Laufzeit und SSH. Unter jeder Seite stehen Version und Baudatum des Images.

Jede gespeicherte Änderung an Netzwerk, Freigaben, SSH oder Zeit und das Anlegen oder Löschen eines Benutzers startet die Dienste neu, auch SMB. Laufende Kopiervorgänge brechen dabei ab. Dauert das länger als eine Sekunde, meldet die Seite „Die Änderungen werden übernommen“ und lädt sich selbst neu; bis dahin nimmt die Oberfläche keine weitere Änderung an.

### Netzwerk ändern

Unter „Netzwerk“ lassen sich Name, DHCP oder feste Adresse, Gateway und DNS ändern. Eine neue Adresse gilt erst, wenn sie innert 90 Sekunden in der Oberfläche unter der neuen Adresse bestätigt wird (dort neu anmelden). Sonst, auch nach einem Neustart, gilt wieder die vorige. Eine reine Namensänderung gilt sofort.

## Platten

Unter „Platten“ stehen Platten mit SMART-Zustand und die Volumes mit Zustand und Belegung. Volumes lassen sich anlegen, löschen und, bei einem eingeschränkten RAID 1, mit einer neuen Platte ergänzen. Jede löschende Aktion zeigt zuerst die betroffenen Platten und verlangt das Wort `LÖSCHEN` (englisch `DELETE`). Während eines Vorgangs nimmt die Oberfläche keine weitere Änderung an Platten, Netzwerk, Benutzern, Passwörtern der Benutzer und Freigaben an.

„Details“ bei einer Platte zeigt Modell, Seriennummer, Firmware, Temperatur, Betriebsstunden, Einschaltvorgänge, umgelagerte, ausstehende und nicht korrigierbare Sektoren mit Einordnung, die Attributtabelle und frühere Selbsttests. Angestossen werden Selbsttests dort nicht.

Haben sich die Platten seit der Bestätigungsseite geändert, wird nichts gelöscht; die Aktion ist dann neu auszulösen. Die Seiten warten nicht auf die Platten: Dauert die Abfrage länger als eine Sekunde, steht dort „Die Platten werden abgefragt“ und die Seite lädt sich selbst neu. Nach 20 Sekunden ohne Antwort meldet sie „Die Platten antworten nicht“.

Oben rechts lässt sich die Darstellung wählen: „Auto“ folgt dem Betriebssystem, „Hell“ und „Dunkel“ übersteuern es. Die Wahl gilt je Browser (Cookie).

Unter „Info“ stehen die Version des Images, der Zeitpunkt des Baus und die enthaltene Software mit Versionen.

## System

Unter „System“:

- SSH ein- und ausschalten, öffentliche Schlüssel hinterlegen. Schlüssel in `/config/ssh/authorized_keys` gelten zusätzlich.
- Zeitzone (Vorgabe UTC, Sommerzeit wird automatisch umgestellt). Anzeige, Stellen von Hand und Systemprotokoll verwenden sie; die Hardware-Uhr läuft in UTC.
- Zeitserver (Vorgabe `pool.ntp.org`), oder die Uhr von Hand stellen.
- Passwort der Oberfläche ändern; andere Anmeldungen enden dabei.
- Neu starten und herunterfahren, jeweils mit Rückfrage.

## Aktualisieren

> Am 01.01.2027 am Gerät geprüft: auf eine neuere und eine ältere Version, und mit eingehängtem RAID 1. Fehlerfälle beim Schreiben (Stromausfall, defekter Sektor) sind am Gerät nicht erprobt.

Kernel und System werden zusammen mit einer Datei `ts201-<Version>.update` ersetzt. [Bauen](Image-bauen.md#image-fürs-flash) erzeugt sie.

1. Unter „System“, Abschnitt „Aktualisieren“, die Datei wählen und hochladen.
2. Das Gerät prüft die Datei und zeigt die installierte und die neue Version mit Baudatum. Auch eine ältere Version lässt sich installieren. Ein Paket, das nach 10 Minuten nicht installiert ist, wird gelöscht.
3. „Installieren“. **Nicht ausschalten.** Die Status-LED ist während des Schreibens rot.
4. Nach einigen Minuten startet das Gerät neu, die LED wird grün. „Info“ zeigt die neue Version.

Einstellungen, Schlüssel, Passwörter und die Daten auf den Platten bleiben. Vor dem Zurückgehen auf eine Version vor 0.3.0 die Gruppen löschen und die Zeitzone auf UTC stellen: ältere Versionen kennen beides nicht und verwerfen sonst die ganze Konfiguration. U-Boot, seine Umgebung und der Vendor-Bereich werden nie geschrieben.

Abgelehnt wird eine Datei, die kein Paket für das TS-201 ist, unvollständig oder beschädigt. Nicht installiert wird, solange ein Vorgang auf den Platten läuft oder eine Netzänderung unbestätigt ist, und nur, wenn das System aus dem Flash läuft. Während des Schreibens nimmt das Gerät keine Änderung mehr an; die Dateifreigaben sind beendet.

**Das Kabel wird wieder nötig**, wenn während des Schreibens der Strom ausfällt, das Schreiben misslingt oder das neue Image nicht startet. Es gibt im Flash keinen Platz für eine zweite Kopie. Dann: [Flash schreiben und zurück zu QNAP](../hardware/ts201-wiederherstellung.md). Misslingt das Schreiben, startet das Gerät nicht neu, die LED bleibt rot, und die serielle Konsole meldet `UPDATE FAILED`.

Ohne Oberfläche, per SSH (die Verbindung bleibt dabei stehen):

    ts201-web flash /tmp/ts201-0.2.0.update

## Benutzer und Freigaben

In der Oberfläche unter „Benutzer“ und „Freigaben“, als Tabellen mit den Aktionen je Zeile. Löschen fragt nach. Auf der Seite „Benutzer“ stehen auch die Gruppen: Eine Freigabe kann einer Gruppe Lese- oder Schreibrechte geben; Schreiben gewinnt vor Lesen. Passwörter für SMB brauchen dort mindestens 8 Zeichen. Das Löschen einer Freigabe lässt die Dateien liegen. Solange eine Netzänderung nicht bestätigt ist, lassen sich Benutzer und Freigaben nicht ändern.

Ohne Oberfläche:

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

- Eine Freigabe ohne Benutzer, auf einem fehlenden Volume oder mit einem Verzeichnis, das sich nicht anlegen lässt, wird nicht angeboten; `apply` meldet das.
- Ist die Datei fehlerhaft, ändert `apply` nichts. Beim Start gilt dann die letzte gute Datei (`/config/ts201.conf.good`), sonst DHCP und SSH.
- Zusätzliche SSH-Schlüssel in `/config/ssh/authorized_keys` bleiben gültig, bis man sie dort entfernt.
- Bei geänderten Netzwerkeinstellungen startet `apply` das Netz neu.

Zugriff vom Mac: `smb://<IP>/photos`. Unterstützt wird SMB 2.10 und neuer.
