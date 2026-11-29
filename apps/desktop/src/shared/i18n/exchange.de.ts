import type { Messages } from './types';

/** German strings of the exchange features: Gerber to board (part of `de`). */
export const exchangeDe: Messages['exchange'] = {
  gerber: {
    title: 'Gerber-Dateien importieren',
    intro:
      'Baut aus Fertigungsdaten eine bearbeitbare Platine: Züge werden Leiterbahnen, Flashes Pads, durchkontaktierte Bohrungen Vias oder bedrahtete Pads, Kupferflächen Zonen. Die Netze ergeben sich aus dem Kupfer, das sich berührt; ihre Namen kommen aus den X2-Attributen der Dateien oder aus einer IPC-D-356-Netzliste.',
    files: 'Dateien',
    file: 'Datei',
    kind: 'Art',
    role: 'Verwendet als',
    none: 'Keine verwendbare Datei gefunden. Wähle Gerber-, Excellon-Bohr- und IPC-D-356-Dateien oder ein ZIP-Archiv mit ihnen.',
    noCopper: 'Wähle mindestens eine Kupferlage.',
    name: 'Projektname',
    location: 'Speicherort',
    change: 'Ändern…',
    target: 'Das Projekt wird in {path} angelegt',
    start: 'Platine erstellen',
    reading: 'Dateien werden gelesen…',
    importing: 'Platine wird erstellt…',
    kinds: {
      gerber: 'Gerber',
      drill: 'Excellon',
      netlist: 'IPC-D-356',
      other: 'Andere',
    },
    roles: {
      cuTop: 'Kupfer oben',
      cuBottom: 'Kupfer unten',
      inner: 'Innenlage {n}',
      maskTop: 'Lötstopp oben',
      maskBottom: 'Lötstopp unten',
      pasteTop: 'Paste oben',
      pasteBottom: 'Paste unten',
      silkTop: 'Bestückungsdruck oben',
      silkBottom: 'Bestückungsdruck unten',
      outline: 'Platinenumriss',
      drill: 'Bohrdatei',
      netlist: 'Netzliste (IPC-D-356)',
      ignore: 'Nicht verwendet',
    },
    reportTitle: 'Platine aus Gerber-Dateien erstellt',
    reportIntro: 'Die Platine liegt im neuen Projekt. Sie enthält:',
    showReport: 'Bericht anzeigen',
    counts: {
      layers: 'Kupferlagen',
      tracks: 'Leiterbahnen',
      vias: 'Vias',
      pads: 'Pads',
      parts: 'Bauteile',
      loosePads: 'Einzelne Pads',
      zones: 'Zonen',
      nets: 'Netze',
      namedNets: 'In den Dateien benannt',
      drawings: 'Zeichnungen',
      holes: 'Bohrungen',
    },
    notes: 'Hinweise',
    noNotes: 'Alles wurde ohne Probleme gelesen.',
    note: {
      noDrill:
        'Keine Bohrdatei: Vias und bedrahtete Pads ließen sich nicht von SMD-Pads unterscheiden.',
      noOutline: 'Keine Umrissdatei: Der Umriss ist ein Rechteck 1 mm um das Kupfer.',
      emptyOutline:
        'Die Umrissdatei enthält keine Linien: Der Umriss ist ein Rechteck 1 mm um das Kupfer.',
      oddDraws: '{0} Züge mit nicht runden Blenden wurden zu Kupferflächen.',
      shorts:
        '{0} Kupfergruppen verbinden Netze verschiedener Namen (Kurzschlüsse in den Dateien): {1}. Prüfe sie mit der Design-Rule-Prüfung.',
      generatedNets:
        'Die Dateien benennen keine Netze: {0} Netze sind nach ihrem ersten Pad benannt.',
      loosePads:
        '{0} Pads gehören in den Dateien zu keinem Bauteil und wurden Bauteile mit einem Pad (P1, P2, …). Eine IPC-D-356-Netzliste oder Gerber-X2-Dateien benennen die Bauteile.',
      viaOpenings:
        '{0} Vias haben Öffnungen im Lötstopp; die Ausgaben decken Vias ab, solange das nicht ausgeschaltet ist.',
      warnings: '{0}: {1} Probleme wurden beim Lesen übersprungen.',
    },
  },
};
