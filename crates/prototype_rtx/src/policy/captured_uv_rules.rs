#[derive(Clone, Copy)]
struct Rule {
    ps: u64,
    vs: u64,
    uv: i32,
}

const RULES: &[Rule] = &[
    Rule { ps: 0xAD1D07A9D5D14821, vs: 0xC54256E377F18198, uv: 0 },
    Rule { ps: 0x26632311C1D3EB18, vs: 0x32A48FBE7797F74F, uv: 0 },
    Rule { ps: 0x1B6A87832A526035, vs: 0x67035272E57C73C5, uv: 0 },
    Rule { ps: 0x693A12B59715A972, vs: 0x8757A0E1F73A4629, uv: 0 },
    Rule { ps: 0x00A2287BEB684904, vs: 0x3FDD744638ECD359, uv: 0 },
    Rule { ps: 0x027E63AC7457FCF4, vs: 0x5EFD570DA29E593F, uv: 0 },
    Rule { ps: 0x051B46CFCCDBE5F1, vs: 0x3C16385EBFD80ABE, uv: 0 },
    Rule { ps: 0x056C7CF9E1326514, vs: 0x5D563C3707207401, uv: 0 },
    Rule { ps: 0x0B584BAD6A40B197, vs: 0x3F11EF8C3428BA76, uv: 0 },
    Rule { ps: 0x0E87043307EFE436, vs: 0x44352C16850D5A15, uv: 0 },
    Rule { ps: 0x16FC8DF6E1FCE398, vs: 0x00A808FA0AE0C251, uv: 0 },
    Rule { ps: 0x1E455D3F1CE1D32B, vs: 0x890287798EEAB50D, uv: 0 },
    Rule { ps: 0x2075EF9EC6AB975A, vs: 0x4BC8BC9BF3F4BF99, uv: 0 },
    Rule { ps: 0x2575B2904D5FA96F, vs: 0xF7710CF7D6E50CF1, uv: 0 },
    Rule { ps: 0x410D765746EFFA2F, vs: 0x77E35B3135D028C2, uv: 0 },
    Rule { ps: 0x447118E0E9B7E09E, vs: 0x5D563C3707207401, uv: 0 },
    Rule { ps: 0x4DE8DE2FBA00F611, vs: 0x3AC4F055EBB30C80, uv: 0 },
    Rule { ps: 0x522AD2D99F090692, vs: 0xFC0F58C2A953561F, uv: 0 },
    Rule { ps: 0x6063774FA92F48A9, vs: 0x6531C66C1D13FF9E, uv: 0 },
    Rule { ps: 0x714AB1BF06511F29, vs: 0x4C14575B8DF8CC13, uv: 0 },
    Rule { ps: 0x77021B5630174397, vs: 0xEC175528F5105D07, uv: 0 },
    Rule { ps: 0x8506C0516ED8C263, vs: 0xDD9C74E4553EC7B8, uv: 0 },
    Rule { ps: 0x8ADBF3B8AD788C61, vs: 0x615EF3965FBEC96B, uv: 0 },
    Rule { ps: 0x8EFEA3C6DEF7F748, vs: 0x29D7237D7CB07992, uv: 0 },
    Rule { ps: 0x910D0A904672A0DB, vs: 0x79993F4298A21F49, uv: 0 },
    Rule { ps: 0x918589140F228439, vs: 0x405534D269E5A593, uv: 0 },
    Rule { ps: 0x93FFFADC8198AA7A, vs: 0x1007DE53BC5A9224, uv: 0 },
    Rule { ps: 0x9A182297FA1ACAB1, vs: 0x68DA6390CA08F851, uv: 0 },
    Rule { ps: 0x9D92716B1487996E, vs: 0xFC4C00CE712CE8BD, uv: 0 },
    Rule { ps: 0xA85261C50A599C4A, vs: 0xFFFD0CCFC21DD0BD, uv: 0 },
    Rule { ps: 0xBF2250119E1A17DD, vs: 0x890287798EEAB50D, uv: 0 },
    Rule { ps: 0xC046791916AB0687, vs: 0xE51407AADE174636, uv: 0 },
    Rule { ps: 0xDAA96BEB8132D9CA, vs: 0xE69246FFE0C07A6B, uv: 0 },
    Rule { ps: 0xDBE881F7B0779D14, vs: 0xF951316978D2629F, uv: 0 },
    Rule { ps: 0xE161B6CB26199615, vs: 0x504208BD5E6C0678, uv: 0 },
    Rule { ps: 0xEBCB1F78DAC2AD90, vs: 0xA761C49304BD4F9B, uv: 0 },
    Rule { ps: 0xF0895C92AED13A30, vs: 0x6474F041C596CC07, uv: 0 },
    Rule { ps: 0xF09D849A2A61F67F, vs: 0x504208BD5E6C0678, uv: 0 },
    Rule { ps: 0xFAC785C4A09020F8, vs: 0xD0F1E1ED75D0482C, uv: 0 },
    Rule { ps: 0x2AB0904D6806E008, vs: 0x9217946E9BC49E5E, uv: 0 },
    Rule { ps: 0x8F297D9055937476, vs: 0x780059C2ECAF5BBE, uv: 0 },
    Rule { ps: 0xA144955438BF455D, vs: 0x5EFC09D442557467, uv: 0 },
    Rule { ps: 0x32D4BFB769F6C4BC, vs: 0x472411AEA125B1C0, uv: 0 },
    Rule { ps: 0x0A3F5D80DDEE8315, vs: 0xFE11DE5C0A4E2D25, uv: 0 },
    Rule { ps: 0xD4D7A6DAD9C5BAE3, vs: 0x386A28ADFD939EF3, uv: 0 },
    Rule { ps: 0x1559FD7CEBA2424E, vs: 0x7213F080B72508C8, uv: 0 },
    Rule { ps: 0x02FDAE35E45CBA5B, vs: 0xCE9E6ADA7A135EB9, uv: 0 },
    Rule { ps: 0x043C5B740E3C5B52, vs: 0x536EE1AF339516DB, uv: 0 },
    Rule { ps: 0x07683B0A77050921, vs: 0x59798CD037A0AFEE, uv: 0 },
    Rule { ps: 0x0A3446E6320C0E45, vs: 0x4D63BA9494DF83B7, uv: 0 },
    Rule { ps: 0x0A3F5D80DDEE8315, vs: 0xFE11DE5C0A4E2D25, uv: 0 },
    Rule { ps: 0x0F98EB9E5C4E4A2B, vs: 0x661B7A545B57650A, uv: 0 },
    Rule { ps: 0x111BDA2AA3B0E98B, vs: 0x7EEE8F5193032130, uv: 0 },
    Rule { ps: 0x12C496BBBD1FFF94, vs: 0x0FCF47DE336A0E21, uv: 0 },
    Rule { ps: 0x15C46C0D97F3380E, vs: 0xFA91D7A7C80AAE8D, uv: 0 },
    Rule { ps: 0x1B415D730AF019AB, vs: 0x97ECC95F5A88CA2A, uv: 0 },
    Rule { ps: 0x1B6A87832A526035, vs: 0x67035272E57C73C5, uv: 0 },
    Rule { ps: 0x1D84B58BC877B0C1, vs: 0xE51407AADE174636, uv: 0 },
    Rule { ps: 0x1E864BE26D4BF9DF, vs: 0xEDAE33CBF290160E, uv: 0 },
    Rule { ps: 0x2524FC5B349C88BB, vs: 0xCE71B440CD850ACE, uv: 0 },
    Rule { ps: 0x267DC235C390A425, vs: 0xF8F562E41A5A429C, uv: 0 },
    Rule { ps: 0x27ED79682177DD91, vs: 0x92F3BF315FBD8E91, uv: 0 },
    Rule { ps: 0x2A5F015BF37BAD77, vs: 0x4656D75FBC0BA14B, uv: 0 },
    Rule { ps: 0x2D73530725E0CBA5, vs: 0x395CB26E23C1E498, uv: 0 },
    Rule { ps: 0x2DA45388621A67BD, vs: 0x80FB470E19F6F433, uv: 0 },
    Rule { ps: 0x2F8F7DD0F37D6005, vs: 0x835B1A03F39E086A, uv: 0 },
    Rule { ps: 0x305EDEEF5B08410B, vs: 0xF969BB33AF77CF5A, uv: 0 },
    Rule { ps: 0x3152F56338E8ADCA, vs: 0x3AC4F055EBB30C80, uv: 0 },
    Rule { ps: 0x32346097C448A768, vs: 0x9DEDB8E668CB720C, uv: 0 },
    Rule { ps: 0x32346097C448A768, vs: 0xCEA8030231A9F657, uv: 0 },
    Rule { ps: 0x388D4F0986F40EF8, vs: 0xFA91D7A7C80AAE8D, uv: 0 },
    Rule { ps: 0x39D88853BE1B62DA, vs: 0x477136C577B57014, uv: 0 },
    Rule { ps: 0x3CA1963EEB817207, vs: 0x7EEE8F5193032130, uv: 0 },
    Rule { ps: 0x3E7163F39B719930, vs: 0xEC2F8D24F7CC9D53, uv: 0 },
    Rule { ps: 0x43497D3FE3A7BF00, vs: 0x98CC1594B2A38F7F, uv: 0 },
    Rule { ps: 0x437D21371505493E, vs: 0x1A66ACB1A274F4ED, uv: 0 },
    Rule { ps: 0x437D21371505493E, vs: 0x395CB26E23C1E498, uv: 0 },
    Rule { ps: 0x479F6E5E0C29C615, vs: 0xB40756BF74B09B61, uv: 0 },
    Rule { ps: 0x51ACFB9994C777D1, vs: 0xA27554AF715DD855, uv: 0 },
    Rule { ps: 0x5446A5B22CB4124F, vs: 0xAFBAD98A178D5710, uv: 0 },
    Rule { ps: 0x5530661E7E0EB5E1, vs: 0x10C848D48D5087CC, uv: 0 },
    Rule { ps: 0x598B5D7BBFCFE315, vs: 0x649AE4C2E54F51A3, uv: 0 },
    Rule { ps: 0x59CC2FE421E8E6DD, vs: 0x4D63BA9494DF83B7, uv: 0 },
    Rule { ps: 0x5E42BA059AFE9EF9, vs: 0xFC0F58C2A953561F, uv: 0 },
    Rule { ps: 0x60F8D2801374E3BB, vs: 0x04BF8D05C322A0D6, uv: 0 },
    Rule { ps: 0x62FF4F8E6A4EAC9A, vs: 0xB98DA60A45A91267, uv: 0 },
    Rule { ps: 0x6946958CF3D3D1AA, vs: 0xB57B7B80C5C406F3, uv: 0 },
    Rule { ps: 0x6D95F6908911ABB3, vs: 0xCC40FE870D54137D, uv: 0 },
    Rule { ps: 0x6E33907794B444CB, vs: 0x1CE49004AAD81EB8, uv: 0 },
    Rule { ps: 0x6EC3D1FF264F4BF4, vs: 0xFB0A5FD1ACD8FEC3, uv: 0 },
    Rule { ps: 0x6F4032AE4A416C12, vs: 0x223136447589F692, uv: 0 },
    Rule { ps: 0x70383F5D67542432, vs: 0x81F46E313EB52A3F, uv: 0 },
    Rule { ps: 0x70D8DA3467D870AF, vs: 0x0A908EEDF105F1D6, uv: 0 },
    Rule { ps: 0x713174EB5A3E8FC3, vs: 0x98C31451D2ACB27C, uv: 0 },
    Rule { ps: 0x73C2786A1F0879EB, vs: 0x6CB279A2C8963DAB, uv: 0 },
    Rule { ps: 0x75048D0322FA56E7, vs: 0x2E389D6E23386A61, uv: 0 },
    Rule { ps: 0x799384F5BBDEDAD9, vs: 0x5D02F12B16FA27AA, uv: 0 },
    Rule { ps: 0x799384F5BBDEDAD9, vs: 0xA8DB564E868956A4, uv: 0 },
    Rule { ps: 0x7A883C859FA5790B, vs: 0xE1AD3B419C57EEE9, uv: 0 },
    Rule { ps: 0x7AA017677B4C5D75, vs: 0x44352C16850D5A15, uv: 0 },
    Rule { ps: 0x7E049A7B59C01EC3, vs: 0xCEA8030231A9F657, uv: 0 },
    Rule { ps: 0x80088817B95B7DBD, vs: 0x9DEDB8E668CB720C, uv: 0 },
    Rule { ps: 0x80088817B95B7DBD, vs: 0xCEA8030231A9F657, uv: 0 },
    Rule { ps: 0x84376F004AD1D9DB, vs: 0x2E73DC864A5DCDC0, uv: 0 },
    Rule { ps: 0x85438402ADABF37A, vs: 0xB74E461E96965546, uv: 0 },
    Rule { ps: 0x868C17A1EC891092, vs: 0x07560E9B73F01750, uv: 0 },
    Rule { ps: 0x87386D1BB3CC4683, vs: 0xCE71B440CD850ACE, uv: 0 },
    Rule { ps: 0x8929FA834CE3871A, vs: 0x97ECC95F5A88CA2A, uv: 0 },
    Rule { ps: 0x8A64A055E21DF2D4, vs: 0x6712AF93574B57E9, uv: 0 },
    Rule { ps: 0x8AA2D72E70D57A70, vs: 0xC5916DDFA80000CD, uv: 0 },
    Rule { ps: 0x746DAB866A7430BD, vs: 0x55E5128A4650EC9C, uv: 0 },
    Rule { ps: 0x0897CAB6309AB058, vs: 0x061E02CDD8FB591E, uv: 0 },
    Rule { ps: 0x75179F770E169287, vs: 0xF644E22BCABB85DA, uv: 0 },
    Rule { ps: 0x8AD9300D6318685B, vs: 0xD3B9E08089D12507, uv: 0 },
    Rule { ps: 0x90B97A4D3E22CC7E, vs: 0xFC0F58C2A953561F, uv: 0 },
    Rule { ps: 0x93BC50F5B1B3149A, vs: 0x9A7341CB352BE963, uv: 0 },
    Rule { ps: 0x99AD910342D70B5A, vs: 0x536EE1AF339516DB, uv: 0 },
    Rule { ps: 0x9E587EEAAE8E8222, vs: 0x115DB4EE2F8796A8, uv: 0 },
    Rule { ps: 0xA0051BEEB5C54AD5, vs: 0xF7F75041CE18ADF2, uv: 0 },
    Rule { ps: 0xA24B12082B636DAD, vs: 0xC8D3AEA3ECE1D9B3, uv: 0 },
    Rule { ps: 0xA31896FC69E65E46, vs: 0x6071753141EA4784, uv: 0 },
    Rule { ps: 0xA8464942A05A00C6, vs: 0x4D63BA9494DF83B7, uv: 0 },
    Rule { ps: 0xB1929B816C9FCB94, vs: 0x04BF8D05C322A0D6, uv: 0 },
    Rule { ps: 0xB3C83A7D3858A46F, vs: 0x3AC4F055EBB30C80, uv: 0 },
    Rule { ps: 0xB3C83A7D3858A46F, vs: 0x4656D75FBC0BA14B, uv: 0 },
    Rule { ps: 0xB8CEA50E7314F106, vs: 0xE8EE89F9CA3F4BE0, uv: 0 },
    Rule { ps: 0xBC6E20D68E89C003, vs: 0xA8DB564E868956A4, uv: 0 },
    Rule { ps: 0xBEC7C3A003568D19, vs: 0x748749433BC9D713, uv: 0 },
    Rule { ps: 0xC23B34FE2EA7CF58, vs: 0x3694564FC3E4C48A, uv: 0 },
    Rule { ps: 0xC47E4AD372BF2461, vs: 0xD935A201184804DA, uv: 0 },
    Rule { ps: 0x8A85DCACD635C803, vs: 0x409761DB63860A76, uv: 0 },
    Rule { ps: 0xC5B24D9936EA159A, vs: 0xE51407AADE174636, uv: 0 },
    Rule { ps: 0xC616FE58A7336902, vs: 0x5D02F12B16FA27AA, uv: 0 },
    Rule { ps: 0xC616FE58A7336902, vs: 0xA8DB564E868956A4, uv: 0 },
    Rule { ps: 0xCAD3721904D21DBA, vs: 0xBA60254830984CE3, uv: 0 },
    Rule { ps: 0xCBCEF46BB22A3D94, vs: 0x67035272E57C73C5, uv: 0 },
    Rule { ps: 0xCBCEF46BB22A3D94, vs: 0x838300521A88A4D9, uv: 0 },
    Rule { ps: 0xDBE881F7B0779D14, vs: 0x11B7791114C78E07, uv: 0 },
    Rule { ps: 0xDD2B472CBB35CA76, vs: 0x26FAB85C4DCEB08E, uv: 0 },
    Rule { ps: 0xDD9383B63F60851B, vs: 0x3EA379D936C4D6F5, uv: 0 },
    Rule { ps: 0xE020845CD98F6E71, vs: 0x5D02F12B16FA27AA, uv: 0 },
    Rule { ps: 0xE0BBB1DA13C7816B, vs: 0xFB0A5FD1ACD8FEC3, uv: 0 },
    Rule { ps: 0xEB76EDF3FE514415, vs: 0x3DBBCA96CA4092F2, uv: 0 },
    Rule { ps: 0xEF55A6A3B93E045F, vs: 0x02675D96A496CCC1, uv: 0 },
    Rule { ps: 0xF2F322B5C0F0CEA4, vs: 0xB3DBF46CC6FFF36B, uv: 0 },
    Rule { ps: 0xF5E6E3FAEC89FA09, vs: 0x4656D75FBC0BA14B, uv: 0 },
    Rule { ps: 0xF64FDE5CBAEB6A90, vs: 0x28B823290CAE7D88, uv: 0 },
    Rule { ps: 0xF771FBD90F07AE1A, vs: 0xFC0F58C2A953561F, uv: 0 },
    Rule { ps: 0xF93B1BF3FFE6D33A, vs: 0x10C848D48D5087CC, uv: 0 },
    Rule { ps: 0xF93B1BF3FFE6D33A, vs: 0x6CB279A2C8963DAB, uv: 0 },
    Rule { ps: 0xFE593330619168F1, vs: 0x11B7791114C78E07, uv: 0 },
    Rule { ps: 0xFFAC9CE7F05817CE, vs: 0xCEA8030231A9F657, uv: 0 },
    Rule { ps: 0xFFF936B963ECD8F1, vs: 0x5D02F12B16FA27AA, uv: 0 },
];

#[inline]
const fn bucket(p: u64, v: u64) -> usize {
    ((p ^ (p >> 32) ^ v ^ (v >> 32)) as usize) & 511
}

const SLOTS: [u16; 512] = {
    assert!(RULES.len() < 512);
    let mut table = [0u16; 512];
    let mut i = 0;
    while i < RULES.len() {
        let mut pos = bucket(RULES[i].ps, RULES[i].vs);
        while table[pos] != 0 {
            pos = (pos + 1) & 511;
        }
        table[pos] = (i + 1) as u16;
        i += 1;
    }
    table
};

#[inline]
pub fn captured_texcoord_index(ps: u64, vs: u64) -> i32 {
    let mut pos = bucket(ps, vs);
    while SLOTS[pos] != 0 {
        let rule = RULES[(SLOTS[pos] - 1) as usize];
        if rule.ps == ps && rule.vs == vs {
            return rule.uv;
        }
        pos = (pos + 1) & 511;
    }
    -1
}
