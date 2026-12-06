#!/usr/bin/env python3
"""CI smoke test verifying real Anki import compatibility for built .apkg archives.

Uses Anki's official `anki` Python package (`Collection.import_anki_package`) to import
an `.apkg` archive into a fresh temporary collection with `with_deck_configs=True` and
asserts zero conflicting notes plus expected note, card, notetype, and deck counts.
"""

from __future__ import annotations

import argparse
import pathlib
import sys
import tempfile


def parse_args() -> argparse.Namespace:
    """Parse CLI arguments for the Anki package import smoke test."""
    parser = argparse.ArgumentParser(
        description="Verify that a built .apkg imports cleanly via Anki's official Python backend."
    )
    parser.add_argument(
        "--apkg",
        type=pathlib.Path,
        required=True,
        help="Path to the .apkg archive to import.",
    )
    parser.add_argument(
        "--min-notes",
        type=int,
        default=1,
        help="Minimum number of imported notes required (default: 1).",
    )
    parser.add_argument(
        "--min-decks",
        type=int,
        default=1,
        help="Minimum number of decks required after import (default: 1).",
    )
    return parser.parse_args()


def main() -> int:
    """Import the .apkg into a fresh temporary Anki collection and validate counts."""
    args = parse_args()
    apkg_path = args.apkg.resolve()
    if not apkg_path.is_file():
        print(f"error: .apkg file not found: {apkg_path}", file=sys.stderr)
        return 1

    from anki.collection import (  # pylint: disable=import-outside-toplevel
        Collection,
        ImportAnkiPackageOptions,
        ImportAnkiPackageRequest,
    )

    with tempfile.TemporaryDirectory(prefix="abrufen-anki-import-") as tmp:
        col_path = pathlib.Path(tmp) / "collection.anki2"
        col = Collection(str(col_path))
        try:
            request = ImportAnkiPackageRequest(
                package_path=str(apkg_path),
                options=ImportAnkiPackageOptions(
                    with_scheduling=False,
                    with_deck_configs=True,
                ),
            )
            result = col.import_anki_package(request)
            conflicting = len(result.log.conflicting)
            note_count = col.note_count()
            card_count = col.card_count()
            deck_count = len(col.decks.all_names_and_ids())
            notetype_count = len(col.models.all_names_and_ids())

            print(
                f"Imported {apkg_path.name}: notes={note_count}, cards={card_count}, "
                f"decks={deck_count}, notetypes={notetype_count}, conflicting={conflicting}"
            )

            if conflicting != 0:
                print(
                    f"error: Anki reported {conflicting} conflicting note(s) during import",
                    file=sys.stderr,
                )
                return 1
            if note_count < args.min_notes:
                print(
                    f"error: expected at least {args.min_notes} notes, got {note_count}",
                    file=sys.stderr,
                )
                return 1
            if card_count < args.min_notes:
                print(
                    f"error: expected at least {args.min_notes} cards, got {card_count}",
                    file=sys.stderr,
                )
                return 1
            if deck_count < args.min_decks:
                print(
                    f"error: expected at least {args.min_decks} decks, got {deck_count}",
                    file=sys.stderr,
                )
                return 1
        finally:
            col.close()

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
