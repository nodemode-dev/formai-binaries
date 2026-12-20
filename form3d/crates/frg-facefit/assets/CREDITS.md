# Face template credits

`ict_face.bin` is derived from ICT-FaceKit Light, https://github.com/ICT-VGL/ICT-FaceKit, released under the MIT licence (its README states "ICT-FaceKit is released under the MIT license").

Copyright (c) 2020 USC Institute for Creative Technologies. Core contributors listed by the project: Kalle Bladin, Owen Ingraham, Yajie Zhao, Pratusha Prasad, Xinglei Ren, Bipin Kishore, Marcel Ramos; internships Yuka Murata, Tal Rastopchin, Xiang Li.

The full MIT licence text is in the repository `NOTICE`.

Changes made by `setup/tools/ict_face_template.py`: scaled from centimetres to metres; kept vertices 0 to 24590 (face, head and neck, mouth socket, eye sockets, gums and tongue, teeth, eyeballs) and dropped lacrimal fluid, eye blend, eye occlusion and eyelashes; split the gums and tongue block into upper gums, lower gums and tongue and reordered those vertices; stored the expression shapes as sparse quantised deltas under ARKit names (browInnerUp and cheekPuff are the sums of the left and right ICT shapes; cheekRaiser, pupilDilate and the single-sided brow and cheek puff shapes are kept as ext_ shapes); added a synthesised tongueOut shape; added a mirror vertex map and eyeball centre points.

Not used: the 100 identity PCA shape vectors, and the full ICT Face Model (released under a different USC licence).

Reference for the paper behind the data: Li et al., "Learning Formation of Physically-Based Face Attributes", CVPR 2020, arXiv 2004.03458.
