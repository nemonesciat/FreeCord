# FreeCord • First Tide

First playtest design for an original Discord strategy game. Each player leads an island community racing to connect the coast with signal beacons. The interesting choice is whether to spend a short turn exploring, growing inland or claiming a valuable headland. No Freeciv runtime, protocol, rulesets or art.

## Target interface (map and build menu planned)

One shared campaign post shows the deadline, ready count and public scores. Each player has a private bot message with their own map, remaining orders, stores and next income. Keep the map, status and controls in one edit. A channel command can recreate a lost panel. DMs are optional.

    Lark Bay   ·   Turn 6/24   ·   3 orders   ·   7 stores (+2)
    [square map centered on the scout]
    Scout on coastal ridge   ·   Beacon costs 4
    [Survey]   [ ↑ ]   [Build]
    [ ← ]      [Map]   [ → ]
    [Undo]     [ ↓ ]   [Ready]

North stays up. Build opens legal projects with cost and projected income. Map toggles local and explored views without spending an order. Arrows preview an itinerary on the known map. Unknown tiles allow a tentative final step, never a preview of hidden terrain. Undo removes the last draft order. Ready locks the draft. Show the exact plan before locking if it spends stores. There is no tapping tiny tiles or typing coordinates.

## Playtest rules

Use [first-tide.json](rules/first-tide.json) as the versioned balance file. All distances are Manhattan. Start on a meadow with a settlement and a permanent scout. Use a hand-authored test board with connected land, equally distant starting access to coastal ridges and no overlapping starting vision. A coast touches sea orthogonally.

1. Plan up to three sequential orders per turn across the entire community. A scout moves one orthogonal land tile per move. Scouts can share a tile. Settlements and beacons are permanent and exclusive to a tile.
2. Settle on an empty meadow or grove under the scout at least three steps from every settlement. A beacon requires an empty coastal ridge under the scout within three steps of an owned settlement. This direct connection counts as a link. Survey reveals a wider area around the scout's current position at resolution. No preview reveals new information.
3. Resolve when all are ready or the deadline passes. Use submitted drafts for ready players and pass for everyone else. Process order slot one for everyone, then two, then three. Rotate first player by turn in original seat order. Revalidate against the current state. A blocked move or failed build cancels that player's remaining orders and charges nothing for the failed order. Give a private explanation without disclosing unseen rivals.
4. Pay each settlement its tile yield in stores, including new settlements. Award points for each settlement and linked beacon. Refresh vision around owned structures and scouts. Retain explored terrain and last-seen structures with a turn stamp. Hide unseen scouts. Survey extends vision until the following resolution. Highest score after turn 24 wins, with shared victories for ties.

Example with seven stores on a coastal ridge two steps from the starting town. Build a beacon, move south, survey. End with five stores and gain three points if all orders succeed. Test whether the first beacon creates a runaway lead before adding technology, trade or more units.
