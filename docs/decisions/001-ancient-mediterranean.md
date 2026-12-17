# 001 · An ancient Mediterranean setting for FreeCord

**17 December 2026 · Setting agreed · Design proposals open for review**

## Decision

FreeCord will draw its playable cultures from the ancient Mediterranean. Roman, Greek and Egyptian societies are examples of the direction we like. **The starting roster is still open.** Approving this document leaves the choice of factions, dates, abilities and artwork for a later decision.

We want players to recognize a community from its buildings and remember it for a decision they made while playing. The test is simple. If we both spot the same headland, what might make one of us race to light a beacon while the other turns inland?

## Why this fits First Tide

We already play on an island. A scout explores the coast, settlements support expansion, and beacons reward control of headlands. Those choices give us a way to try out the setting with the game we have today. We can learn a lot before we add fleets, armies or a technology tree.

The main tradeoff is historical scope. “Greek” could mean a collection of city-states or one particular city. “Egyptian” leaves centuries of possible reference points. A broad label is useful for brainstorming, but it gives an artist little guidance about which buildings belong together.

**I propose keeping the island fictional.** Give each candidate a named place and a reference period before choosing its architecture or mechanics. Decide together whether everyone needs to fit the same historical window. Describe abilities as choices made by a particular community, and give the historical inspiration a source when we pitch a specific faction.

## Three possible directions

These are game design sketches. The names are working labels, and the rules and visual ideas can be swapped or discarded independently. None of these abilities are in the current build.

| Starting point | One rule to try | Decision for the player | Visual cue to explore |
| --- | --- | --- | --- |
| Roman-inspired colony | Spend two orders instead of one to reduce the cost of founding a settlement from five stores to four. | Give up a move to save supplies, or keep moving toward better land? | A straight street between two rows of roofs |
| Greek-inspired coastal city | A settlement beside the sea can support a beacon four steps away instead of three. | Take a less productive coastal site to reach a second headland? | A long shaded portico facing the water |
| Egyptian-inspired farming community | A settlement on a meadow can spend one order to turn that turn’s two stores into one extra point. | Take points now, or save the stores for expansion? | A courtyard enclosed by flat-roofed buildings |

Each sketch has a different risk. The first could give too large an opening advantage. The second depends on the coastline. The third could become an automatic choice once stores stop being scarce. Those are reasons to test the rules before we invest in art.

## What the renderer needs from this decision

The current [renderer](../../src/iso.rs) marks your scout with a gold ring and uses different cloak colors for player seats. Buildings currently look the same regardless of ownership. We should settle two questions before changing the [replay format](../../src/replay.rs).

1. **What identifies the player?** If both of us choose the same culture, we still need to tell our towns apart. One option is to reserve a banner or trim color for the player and use building shapes for the culture.
2. **What should an encounter reveal?** A distinctive roof can reveal a rival’s identity and abilities. Should discovering a settlement be enough to learn that information?

For an art test, one settlement shown at actual Discord phone size would be enough. Can we distinguish two cultures in grayscale, then distinguish two owners using the same culture? The artist should choose which details carry that information. No asset list is assigned here.

## First experiment

Pick two ideas, including alternatives proposed in review. Walk through six turns on the same island, swap abilities, and repeat from the same starting positions. Use the existing art and track the experimental rules by hand.

After each run, record the first turn when an ability changed a move, the alternative the player gave up, and whether the opponent could understand what happened. If the best move was always obvious, revise the rule. If a starting position made the ability useless, revisit the map or the ability before adjusting numbers.

## Questions for this review

- Should we choose a shared historical window, or allow each community its own reference period?
- Should players choose broad cultures or specific cities and kingdoms? Which two would you most enjoy testing first?
- What should a player be able to recognize from a single settlement at phone size?
- Which rule would change your opening move? Feel free to replace all three.

The next decision should name the first two playtest candidates and one rule to test for each. We can choose the full roster after playing them.
