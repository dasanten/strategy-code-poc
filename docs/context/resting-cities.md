# Resting cities

Settled with Daniel on 2026-12-09 (ADR 0049, Epics 132 to 134). The world is far larger than what
the game works out each tick: it works out only what is awake.

- **Resting city:** a city whose home routine the game no longer plays tick by tick. It was played
  in full for a **measured day**, and from then on each game day adds that day's result again.
  Resting is a shortcut, never a rule of its own: the full simulation stays the truth, and a
  resting city must fare about as it would have fared played in full. Every kind of city rests by
  the same rule: a Player's, an NPC city, a trading post, the Trade Org HQ. A Player is not told
  which cities rest and can't tell from what they hold.
- **About as in full:** what a rested city holds lies within what the same city held played in full
  several times from the same moment, give or take a little. The plays differ in a few Food more or
  less and in when its people eat, each up to a meal earlier or later, since at rest their hunger
  stands still and they wake to eat at other hours. (Daniel, 2026-12-12, #1884.)
- **Awake:** a city played tick by tick, as every city was before. A city is awake while it is
  watched, while a traveller is in its reach, while it is under attack or an alarm runs, and
  until its next measured day is done. One of its own people sent out beyond its reach is a
  traveller from the moment they are sent: the city measures its day without them at once, and only
  waits with going to rest until they have left the reach. One of its people Down out of its reach
  keeps it awake only while somebody is on the way to revive them. (Daniel, 2026-12-10, #1826,
  #1832.)
- **Home routine:** what the residents of a city do who never leave its reach in a day: working
  its workplaces, carrying inside it, building, eating, training, researching, pairing. Whoever is sent out is
  no part of it until they are home again. Only the home routine rests.
- **Reach:** the City area and the city's workplaces a short walk beyond it (a balance number).
  A workplace further out is not in reach: whoever works it is a traveller. Around such a
  workplace its grounds are in reach too, as a City area is around its buildings. The land between
  is nobody's reach, but the city's own residents, horses and carriages crossing it are still at
  home, unless they were sent out beyond the reach: then they travel until they are back in it. No
  tile and no workplace is in the reach of two cities: a City area goes before a workplace's grounds,
  then the nearer building decides, then the older city.
- **Traveller:** anyone outside the reach of their own city, or in the reach of another: caravans,
  traders, wandering traders, haul routes between cities, scouts, armies, vessels and their crews,
  drifters, and a resident sent anywhere beyond reach. **The land is always real:** a traveller is
  played every tick wherever they are, seen in Sight, met, robbed and fought as ever. Nothing a
  traveller carries arrives without being carried.
- **Measured day:** one game day of a city played in full, of which the game keeps the result:
  what each storage, pile and workplace gained and lost, what each resident ate, learned and
  wore out, what its nodes gave. A measured day holds for as long as the next day would go the
  same way. One of its own people setting out or coming home does not end it: it goes on without or
  with them. What they take from the city or bring to it does end it, but for their own gear and the
  Food they take along for their way or still have when they come home (Daniel, 2026-12-11): that
  is their own, and the city's Food is put right for it, as for what they ate.
  How (T135.12): a day in which a Book is written, carried or put down ends it too, as a Book is
  only ever written once.
- **Waking:** a resting city wakes, with every resident where they stood when it went to rest and
  its goods as the days since have left them, when
  - a Player enters its city view (Watching);
  - a traveller enters its reach, whoever they belong to, friend or thief, or comes near enough to
    see or shoot into it (a balance number), and it stays awake while they are there; its own
    people only once they are back in its reach. One sent out who is still on their own city's
    land, its reach or the land between it and its workplaces, comes to no other city yet
    (#1877; Daniel, 2026-12-12);
  - an order, script, queue, workplace setting, build order or Realm order changes for one of
    its residents or buildings, or one of its residents is sent beyond reach;
  - its measured day stops being true: a stock runs out or a storage fills, a building is
    finished, decays or is torn down, a node runs dry, someone is born, grows up, goes Down or
    dies, at home or out in the land, its NPC plan picks something new. What its plan goes
    by can change between one planning pass and the next, so a city with an NPC plan goes to
    rest only right after a pass of it: one whose day ends between two waits awake on its day
    for the next, at most an hour (#1899; Daniel, 2026-12-12).
- **Back to rest:** a city that wakes only for a visit, with nothing changed, goes back to rest on
  the same measured day when the visitor has left. What a visitor takes, brings or eats in the
  reach of another city is that city's, and Food that goes bad on them is their own: neither
  changes it (#1877). One whose routine changed is measured again
  first, and so is one whose measured day is as old as a city rests on one (a balance number).
- **Watching:** a Player in a city's city view (Control: the screen). The city is awake while
  anyone watches it. A Player watches one city at a time.
- **Sight of a resting city:** its residents see from where they stood when it went to rest, so a
  Player still sees the land around their resting cities and whoever comes near.
- A resident of a resting city is not on the map between the city and a workplace in its reach,
  so nobody meets them on that walk. Whoever wants what they carry walks into the city or the
  workplace, which wakes it.
