# form3d-anatomy notice

form3d-anatomy
Copyright 2026 NodeAgentc, Inc.

This archive holds anatomy data for form3d's `frg-tissue`. The text files of the pack (`README.md`, `NOTICE.md`, `anatomy.json`), our landmarks with their soft-tissue depths (`landmarks.json`), our muscle path cables (`cables.json`) and the conversion tool that made the data (`convert.py` in nodemode-dev/formai-binaries) are licensed under the Apache License, Version 2.0 (`LICENSE`). The skull geometry is BodyParts3D's, under CC BY 4.0, as below. Installing this pack is optional: an app downloads it when the user turns on facial tissue, and the files come to the user under these licences.

## BodyParts3D

`anatomy/skull.f3anat` holds geometry derived from BodyParts3D 4.0 (part_of build-up, OBJ at 99 % reduction, `partof_BP3D_4.0_obj_99.zip`), published by the Database Center for Life Science, https://dbarchive.biosciencedbc.jp/en/bodyparts3d/.

    BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International

That line is the attribution the licensor asks for. Every app that loads this pack shows it in its About panel and carries it in its own notices. The licence text is `licences/CC-BY-4.0.txt` (Creative Commons Attribution 4.0 International, the SPDX copy).

Changes made by NodeAgentc, Inc. (CC BY 4.0, section 3(a)(1)(B)):

- took 22 bones of the skull (frontal, both parietals, occipital, both temporals, sphenoid, ethmoid, both nasals, both lacrimals, both zygomatics, both maxillae, both palatines, vomer, both inferior nasal conchae and the mandible) and left every other part out;
- moved them into the form3d body frame (x to the subject's left, y up, z to the front: BodyParts3D's x, z and minus y), kept in millimetres;
- simplified each bone by vertex clustering on a 3 mm grid (each cell's vertices merged to their mean, collapsed and repeated triangles dropped) and stored the result as F3ANAT;
- added our own bony landmarks, soft-tissue depths and muscle path cables, which are not BodyParts3D's.

The licensor does not endorse this pack or its use. CC BY 4.0 gives no warranty.

## Not used

No other BodyParts3D part, no earlier BodyParts3D release (older copies elsewhere carry CC BY-SA 2.1 Japan), no Z-Anatomy, no scan of a person, no Epic MetaHuman data and no data from any other face or skull model.
