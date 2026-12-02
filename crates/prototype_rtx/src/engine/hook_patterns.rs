// Each signature starts at the function entry or the CALL opcode.
// ?? masks relative displacements and relocatable addresses.
// Where the builds differ, variants are ordered D331, then 18E4.
const PATTERNS: [(&str, &[&str]); 13] = [
    ("main_view", &[
        "83 EC 6C 53 8B 5C 24 74 8B 4B 0C 56 57 E8 ?? ?? ?? ?? 80 BC 24 80 00 00 00 00 8B F8 74 ?? 8B 47 48",
    ]),
    ("main_renderer_call", &[
        "E8 ?? ?? ?? ?? 5F 5E A3 ?? ?? ?? ?? C6 05 ?? ?? ?? ?? 01 5B 83 C4 6C C2 08 00",
    ]),
    ("visibility", &[
        "83 EC 24 53 8B 5C 24 2C 8B 53 14 8B 4B 08 8B 43 0C 83 C2 07 C1 EA 03 83 C2 03 56 C1 EA 02 BE 00 00 00 00",
        "83 EC 1C 55 8B 6C 24 24 8B 4D 08 8B 45 0C 56 8B 75 14 83 C6 07 C1 EE 03 83 C6 03 57 C1 EE 02 BF 00 00 00 00",
    ]),
    ("occlusion", &[
        "83 EC 20 53 55 56 8B F1 57 8D 4C 24 18 89 74 24 24 E8 ?? ?? ?? ?? 8B 44 24 34 8B 48 04 2B 08 B8 A7 C8 67 DD",
    ]),
    ("sphere", &[
        "83 EC 0C 56 8B F1 8B 4C 24 14 8D 44 24 04 50 51 8D 4E 50 E8 ?? ?? ?? ?? D9 44 24 18 51 D9 1C 24",
    ]),
    ("prep_call_a", &[
        "E8 ?? ?? ?? ?? 84 C0 0F 84 ?? ?? ?? ?? 8B CD E8 ?? ?? ?? ?? 8B 8C 24 BC 03 00 00 50 E8 ?? ?? ?? ?? 8B 4D 58 2B 4D 54 89 44 24 10",
    ]),
    ("prep_call_b", &[
        "E8 ?? ?? ?? ?? 84 C0 0F 84 ?? ?? ?? ?? 8B CE E8 ?? ?? ?? ?? 8B 8C 24 74 03 00 00 50 E8 ?? ?? ?? ?? F3 0F 10 44 24 24 F3 0F 10 4C 24 28",
    ]),
    ("create", &[
        "51 53 56 57 8B F9 8D 9F FC 01 00 00 53 83 CE FF E8 ?? ?? ?? ?? 83 C4 04 33 C0 8D 9B 00 00 00 00",
        "83 EC 08 56 57 83 C8 FF 8B F9 33 F6 8D 64 24 00 80 BC 37 F4 01 00 00 00 74 ?? 83 C6 01 83 FE 08",
    ]),
    ("renderer_call_a", &[
        "E8 ?? ?? ?? ?? 5F 5E 89 84 9D 48 01 00 00 5D 5B 83 C4 0C C2 0C 00",
    ]),
    ("renderer_call_b", &[
        "E8 ?? ?? ?? ?? 8B 4C 24 10 89 84 B9 48 01 00 00 5F 5E 5D 5B 83 C4 24 C2 0C 00",
    ]),
    ("combined", &[
        "51 55 56 8B F1 57 8D BE FC 01 00 00 57 83 CD FF E8 ?? ?? ?? ?? 83 C4 04 33 C0 8D 9B 00 00 00 00",
        "83 EC 08 55 56 83 C8 FF 8B F1 33 ED 8D 64 24 00 80 BC 2E F4 01 00 00 00 74 ?? 83 C5 01 83 FD 08",
    ]),
    ("collect_frame_lights", &[
        "B8 1C 20 00 00 E8 ?? ?? ?? ?? 53 55 56 8B F1 8B 46 04 57 8D 7E 04 89 47 04 8B 4E 14 8B 84 24 30 20 00 00",
    ]),
    // CreateDevice vtable call, followed by publishing its output pointer to a global.
    ("d3d_device_slot", &[
        "8B 86 38 01 00 00 8B 10 57 55 6A 44 51 6A 01 6A 00 50 8B 42 40 FF D0 8B 0F 89 0D ?? ?? ?? ?? 8B CE E8 ?? ?? ?? ?? 8B 07",
    ]),
];
