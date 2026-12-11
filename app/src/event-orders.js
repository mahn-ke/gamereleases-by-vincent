// Hand-curated airing orders for events whose IGDB game list is unordered.
// Keyed by the event's IGDB name; entries are matched against IGDB game names
// (case, punctuation and roman numerals are ignored; `aliases` cover renames).
// Entries without a matching IGDB game (TV shows, unlisted reveals) are skipped,
// and IGDB games missing here follow in the order IGDB editors added their trailers.

// The Game Awards 2026 (Dec 10, 2026): pre-show ("Opening Act") then main show, from
// Worthplaying's running roundup, cross-checked against the presenters' order of appearance
// on Wikipedia (https://en.wikipedia.org/wiki/The_Game_Awards_2026).
const TGA_2026 = [
    // Opening Act
    'C2135',
    'Besiege Together',
    { name: 'Monster Hunter Wilds: Ascendance', aliases: ['Monster Hunter Wilds'] },
    { name: 'Humankind II', aliases: ['Humankind 2'] },
    'The Fall of Sil Myrrha',
    'Ovates of the Wheel',
    'Windblown',
    'Nautus',
    'TankRat',
    'Veera',
    { name: 'Street Fighter 6', aliases: ['Street Fighter 6: Tifa Lockhart'] },
    { name: 'Tales of the Abyss Reprise', aliases: ['Tales of the Abyss: Reprise'] },
    // Main show
    'BioShock: Memento Mori',
    { name: 'BioShock', aliases: ['BioShock Remake'] },
    'The Witcher IV',
    'Dead Rising: Wreckoning',
    'Witchfire',
    'Turok: Origins',
    'Final Fantasy VII Revelation',
    'Kingdom Hearts IV',
    'Project Sanguis',
    'Codename: Rain',
    "Lufona: Lior's Nocturne",
    'Metro 2039',
    '007 First Light',
    'The Duskbloods',
    { name: 'The Cube', aliases: ['Atomic Heart: The Cube'] },
    { name: 'The Lord of the Rings: Legolas', aliases: ['Legolas'] },
    'Exodus',
    'Clutch',
    'Vindictus: Defying Fate',
    'God of War: Laufey',
    { name: 'Hitman: World of Assassination', aliases: ['Hitman: The Standoff'] },
    { name: 'Resident Evil Requiem', aliases: ['Resident Evil Requiem: Echoes of Spencer'] },
    { name: 'The Simpsons: Hit & Run', aliases: ['The Simpsons: Hit & Run Remaster'] },
    'Tomb Raider: Legacy of Atlantis',
    'Lords of the Fallen II',
    'It Takes Another Two',
    'Lost Order',
    'Back 4 Blood 2',
    'Warrants: A Ready or Not Story',
    'Silver Palace',
    'Sword and Fairy: The Twin Blades',
    'Spyro: A Realm Beyond',
    'Sundown',
    'Until Dawn 2',
    'Nakwon: Last Paradise',
    'For the Stars',
    'Armored Core: Prisoner\'s Vigil',
    'Judas',
    'Cinder City',
    'Nekome: Nazi Hunter',
    { name: 'Resident Evil Code: Veronica', aliases: ['Resident Evil Veronica'] },
    'Crossfire',
    'Dawnfire',
    'Injustice 3',
    { name: 'Star Wars: Knights of the Old Republic Remake', aliases: ['Star Wars: Knights of the Old Republic'] },
    { name: 'Forza Horizon 6: Racers Paradise', aliases: ['Forza Horizon 6'] },
    'Ace Attorney: Next Chapter',
];

export const EVENT_ORDERS = new Map([
    ['The Game Awards 2026', TGA_2026],
]);
