//! The words of the interface, in English and German. Adding a text means
//! adding it here in both, which the compiler checks.

macro_rules! texts {
    ($($name:ident: $en:literal, $de:literal;)*) => {
        pub struct Texts {
            $(pub $name: &'static str,)*
        }

        pub static EN: Texts = Texts { $($name: $en,)* };
        pub static DE: Texts = Texts { $($name: $de,)* };
    };
}

texts! {
    nav_record: "Record", "Aufnahme";
    nav_library: "Library", "Bibliothek";
    nav_settings: "Settings", "Einstellungen";

    connecting: "Starting Malve…", "Malve wird gestartet…";
    offline: "The recorder is not running.", "Der Aufnahmedienst läuft nicht.";
    offline_short: "Not running", "Läuft nicht";
    start_recorder: "Start recorder", "Dienst starten";
    off: "Off", "Aus";

    replay_title: "Replay buffer", "Replay-Puffer";
    replay_on: "On: the last moments are always kept", "An: die letzten Momente werden immer behalten";
    replay_off: "Off: nothing is being kept", "Aus: es wird nichts behalten";
    buffered: "Buffered", "Gepuffert";
    save_clip: "Save clip", "Clip speichern";
    last: "Last", "Letzte";
    length_title: "Replay length", "Replay-Dauer";
    record_title: "Recording", "Aufzeichnung";
    record_hint: "Writes everything into one file until you stop.", "Schreibt alles in eine Datei, bis du stoppst.";
    record_start: "Start recording", "Aufnahme starten";
    record_stop: "Stop recording", "Aufnahme stoppen";
    recording_now: "Recording", "Nimmt auf";
    memory: "Memory", "Speicher";
    footage: "Footage", "Material";
    dropped: "Dropped frames", "Verlorene Frames";
    memory_short: "The memory limit makes the buffer shorter than chosen.", "Das Speicherlimit macht den Puffer kürzer als eingestellt.";
    last_saved: "Last saved", "Zuletzt gespeichert";
    play: "Play", "Abspielen";
    show_folder: "Show in folder", "Im Ordner zeigen";

    library_empty: "No clips yet. Press the save hotkey while you play.", "Noch keine Clips. Drück beim Spielen den Speichern-Hotkey.";
    loading: "Loading…", "Lädt…";
    refresh: "Refresh", "Aktualisieren";
    open_folder: "Open folder", "Ordner öffnen";
    rename: "Rename", "Umbenennen";
    delete: "Delete", "Löschen";
    delete_confirm: "Really move to recycle bin?", "Wirklich in den Papierkorb?";
    trim_title: "Trim", "Kürzen";
    trim_start: "Start", "Anfang";
    trim_end: "End", "Ende";
    trim_save: "Save trimmed copy", "Gekürzte Kopie speichern";
    trim_note: "Cuts without re-encoding, so the start snaps to the second before.", "Schneidet ohne Neukodieren, der Anfang rastet auf die Sekunde davor ein.";
    trimmed: "Trimmed copy saved.", "Gekürzte Kopie gespeichert.";
    name_taken: "A clip with this name already exists.", "Ein Clip mit diesem Namen existiert schon.";
    name_invalid: "This name cannot be used for a file.", "Dieser Name geht nicht als Dateiname.";
    close: "Close", "Schließen";

    capture_title: "Capture", "Aufnahmequelle";
    source: "Source", "Quelle";
    source_primary: "Main display", "Hauptbildschirm";
    source_display: "Display", "Bildschirm";
    source_window: "Window", "Fenster";
    window_title: "Part of the window title", "Teil des Fenstertitels";
    fps: "Frame rate", "Bildrate";
    resolution: "Resolution", "Auflösung";
    native: "Native", "Original";
    cursor: "Show mouse pointer", "Mauszeiger aufnehmen";
    video_title: "Video", "Video";
    codec: "Codec", "Codec";
    quality: "Quality", "Qualität";
    quality_low: "Low", "Niedrig";
    quality_medium: "Medium", "Mittel";
    quality_high: "High", "Hoch";
    quality_ultra: "Ultra", "Ultra";
    bitrate: "Fixed bitrate (Mbit/s, 0 = automatic)", "Feste Bitrate (Mbit/s, 0 = automatisch)";
    buffer_title: "Replay buffer", "Replay-Puffer";
    seconds: "Length (seconds)", "Dauer (Sekunden)";
    storage: "Keep it in", "Zwischenspeichern in";
    storage_memory: "Memory", "Arbeitsspeicher";
    storage_disk: "Disk", "Festplatte";
    memory_limit: "Memory limit (MB)", "Speicherlimit (MB)";
    disk_folder: "Buffer folder (empty = default)", "Pufferordner (leer = Standard)";
    output_title: "Files", "Dateien";
    output_folder: "Clip folder (empty = Videos/Malve)", "Clip-Ordner (leer = Videos/Malve)";
    browse: "Browse…", "Durchsuchen…";
    file_name: "File name ({date}, {time})", "Dateiname ({date}, {time})";
    hotkeys_title: "Hotkeys", "Tastenkombinationen";
    hotkey_save: "Save clip", "Clip speichern";
    hotkey_record: "Start/stop recording", "Aufnahme starten/stoppen";
    hotkey_menu: "Open menu", "Menü öffnen";
    general_title: "General", "Allgemein";
    language: "Language", "Sprache";
    language_auto: "System", "System";
    save: "Save", "Speichern";
    discard: "Discard", "Verwerfen";
    saved: "Saved.", "Gespeichert.";
    unsaved: "Unsaved changes", "Ungespeicherte Änderungen";
    not_a_number: "Please enter a whole number:", "Bitte eine ganze Zahl eingeben:";

    menu_hint: "1 clip · 2 last 15 s · 3 last 30 s · R record · Esc close", "1 Clip · 2 letzte 15 s · 3 letzte 30 s · R Aufnahme · Esc zu";
}
