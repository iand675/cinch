//! Żmij/Dragonbox shortest round-trip IEEE-754 binary-to-decimal conversion
//! (1-wide-multiply common path, 0-multiply shorter-interval path) and
//! division-free 8-digit SWAR decimal formatting.
//!
//! References:
//!   - Victor Zverovich, "Żmij: faster floating-point to string conversion" (2025)
//!   - Junekey Jeon, "Dragonbox: A New Floating-Point Binary-to-Decimal Algorithm" (2020)
//!   - Raffaello Giulietti, "The Schubfach way to render doubles" (2018)
//!   - Daniel Lemire / Terje Mathisen, fixed-point SWAR decimal digit packing

const DEC_PAIR_LUT: &[u8; 200] = b"00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899";

const PHI64_MIN_K: i32 = -292;
const PHI64_MAX_K: i32 = 326;

/// Precomputed 128-bit ceiling power-of-10 multipliers `ceil(10^k * 2^(127 - floor(k * log2(10))))`
/// stored as `(hi, lo)` for `k in -292..=326` (619 entries = 9.9 KiB).
#[rustfmt::skip]
static PHI64: [(u64, u64); 619] = [
    (0xff77b1fcbebcdc4f, 0x25e8e89c13bb0f7b), // k=-292
    (0x9faacf3df73609b1, 0x77b191618c54e9ad), // k=-291
    (0xc795830d75038c1d, 0xd59df5b9ef6a2418), // k=-290
    (0xf97ae3d0d2446f25, 0x4b0573286b44ad1e), // k=-289
    (0x9becce62836ac577, 0x4ee367f9430aec33), // k=-288
    (0xc2e801fb244576d5, 0x229c41f793cda740), // k=-287
    (0xf3a20279ed56d48a, 0x6b43527578c11110), // k=-286
    (0x9845418c345644d6, 0x830a13896b78aaaa), // k=-285
    (0xbe5691ef416bd60c, 0x23cc986bc656d554), // k=-284
    (0xedec366b11c6cb8f, 0x2cbfbe86b7ec8aa9), // k=-283
    (0x94b3a202eb1c3f39, 0x7bf7d71432f3d6aa), // k=-282
    (0xb9e08a83a5e34f07, 0xdaf5ccd93fb0cc54), // k=-281
    (0xe858ad248f5c22c9, 0xd1b3400f8f9cff69), // k=-280
    (0x91376c36d99995be, 0x23100809b9c21fa2), // k=-279
    (0xb58547448ffffb2d, 0xabd40a0c2832a78b), // k=-278
    (0xe2e69915b3fff9f9, 0x16c90c8f323f516d), // k=-277
    (0x8dd01fad907ffc3b, 0xae3da7d97f6792e4), // k=-276
    (0xb1442798f49ffb4a, 0x99cd11cfdf41779d), // k=-275
    (0xdd95317f31c7fa1d, 0x40405643d711d584), // k=-274
    (0x8a7d3eef7f1cfc52, 0x482835ea666b2573), // k=-273
    (0xad1c8eab5ee43b66, 0xda3243650005eed0), // k=-272
    (0xd863b256369d4a40, 0x90bed43e40076a83), // k=-271
    (0x873e4f75e2224e68, 0x5a7744a6e804a292), // k=-270
    (0xa90de3535aaae202, 0x711515d0a205cb37), // k=-269
    (0xd3515c2831559a83, 0x0d5a5b44ca873e04), // k=-268
    (0x8412d9991ed58091, 0xe858790afe9486c3), // k=-267
    (0xa5178fff668ae0b6, 0x626e974dbe39a873), // k=-266
    (0xce5d73ff402d98e3, 0xfb0a3d212dc81290), // k=-265
    (0x80fa687f881c7f8e, 0x7ce66634bc9d0b9a), // k=-264
    (0xa139029f6a239f72, 0x1c1fffc1ebc44e81), // k=-263
    (0xc987434744ac874e, 0xa327ffb266b56221), // k=-262
    (0xfbe9141915d7a922, 0x4bf1ff9f0062baa9), // k=-261
    (0x9d71ac8fada6c9b5, 0x6f773fc3603db4aa), // k=-260
    (0xc4ce17b399107c22, 0xcb550fb4384d21d4), // k=-259
    (0xf6019da07f549b2b, 0x7e2a53a146606a49), // k=-258
    (0x99c102844f94e0fb, 0x2eda7444cbfc426e), // k=-257
    (0xc0314325637a1939, 0xfa911155fefb5309), // k=-256
    (0xf03d93eebc589f88, 0x793555ab7eba27cb), // k=-255
    (0x96267c7535b763b5, 0x4bc1558b2f3458df), // k=-254
    (0xbbb01b9283253ca2, 0x9eb1aaedfb016f17), // k=-253
    (0xea9c227723ee8bcb, 0x465e15a979c1cadd), // k=-252
    (0x92a1958a7675175f, 0x0bfacd89ec191eca), // k=-251
    (0xb749faed14125d36, 0xcef980ec671f667c), // k=-250
    (0xe51c79a85916f484, 0x82b7e12780e7401b), // k=-249
    (0x8f31cc0937ae58d2, 0xd1b2ecb8b0908811), // k=-248
    (0xb2fe3f0b8599ef07, 0x861fa7e6dcb4aa16), // k=-247
    (0xdfbdcece67006ac9, 0x67a791e093e1d49b), // k=-246
    (0x8bd6a141006042bd, 0xe0c8bb2c5c6d24e1), // k=-245
    (0xaecc49914078536d, 0x58fae9f773886e19), // k=-244
    (0xda7f5bf590966848, 0xaf39a475506a899f), // k=-243
    (0x888f99797a5e012d, 0x6d8406c952429604), // k=-242
    (0xaab37fd7d8f58178, 0xc8e5087ba6d33b84), // k=-241
    (0xd5605fcdcf32e1d6, 0xfb1e4a9a90880a65), // k=-240
    (0x855c3be0a17fcd26, 0x5cf2eea09a550680), // k=-239
    (0xa6b34ad8c9dfc06f, 0xf42faa48c0ea481f), // k=-238
    (0xd0601d8efc57b08b, 0xf13b94daf124da27), // k=-237
    (0x823c12795db6ce57, 0x76c53d08d6b70859), // k=-236
    (0xa2cb1717b52481ed, 0x54768c4b0c64ca6f), // k=-235
    (0xcb7ddcdda26da268, 0xa9942f5dcf7dfd0a), // k=-234
    (0xfe5d54150b090b02, 0xd3f93b35435d7c4d), // k=-233
    (0x9efa548d26e5a6e1, 0xc47bc5014a1a6db0), // k=-232
    (0xc6b8e9b0709f109a, 0x359ab6419ca1091c), // k=-231
    (0xf867241c8cc6d4c0, 0xc30163d203c94b63), // k=-230
    (0x9b407691d7fc44f8, 0x79e0de63425dcf1e), // k=-229
    (0xc21094364dfb5636, 0x985915fc12f542e5), // k=-228
    (0xf294b943e17a2bc4, 0x3e6f5b7b17b2939e), // k=-227
    (0x979cf3ca6cec5b5a, 0xa705992ceecf9c43), // k=-226
    (0xbd8430bd08277231, 0x50c6ff782a838354), // k=-225
    (0xece53cec4a314ebd, 0xa4f8bf5635246429), // k=-224
    (0x940f4613ae5ed136, 0x871b7795e136be9a), // k=-223
    (0xb913179899f68584, 0x28e2557b59846e40), // k=-222
    (0xe757dd7ec07426e5, 0x331aeada2fe589d0), // k=-221
    (0x9096ea6f3848984f, 0x3ff0d2c85def7622), // k=-220
    (0xb4bca50b065abe63, 0x0fed077a756b53aa), // k=-219
    (0xe1ebce4dc7f16dfb, 0xd3e8495912c62895), // k=-218
    (0x8d3360f09cf6e4bd, 0x64712dd7abbbd95d), // k=-217
    (0xb080392cc4349dec, 0xbd8d794d96aacfb4), // k=-216
    (0xdca04777f541c567, 0xecf0d7a0fc5583a1), // k=-215
    (0x89e42caaf9491b60, 0xf41686c49db57245), // k=-214
    (0xac5d37d5b79b6239, 0x311c2875c522ced6), // k=-213
    (0xd77485cb25823ac7, 0x7d633293366b828c), // k=-212
    (0x86a8d39ef77164bc, 0xae5dff9c02033198), // k=-211
    (0xa8530886b54dbdeb, 0xd9f57f830283fdfd), // k=-210
    (0xd267caa862a12d66, 0xd072df63c324fd7c), // k=-209
    (0x8380dea93da4bc60, 0x4247cb9e59f71e6e), // k=-208
    (0xa46116538d0deb78, 0x52d9be85f074e609), // k=-207
    (0xcd795be870516656, 0x67902e276c921f8c), // k=-206
    (0x806bd9714632dff6, 0x00ba1cd8a3db53b7), // k=-205
    (0xa086cfcd97bf97f3, 0x80e8a40eccd228a5), // k=-204
    (0xc8a883c0fdaf7df0, 0x6122cd128006b2ce), // k=-203
    (0xfad2a4b13d1b5d6c, 0x796b805720085f82), // k=-202
    (0x9cc3a6eec6311a63, 0xcbe3303674053bb1), // k=-201
    (0xc3f490aa77bd60fc, 0xbedbfc4411068a9d), // k=-200
    (0xf4f1b4d515acb93b, 0xee92fb5515482d45), // k=-199
    (0x991711052d8bf3c5, 0x751bdd152d4d1c4b), // k=-198
    (0xbf5cd54678eef0b6, 0xd262d45a78a0635e), // k=-197
    (0xef340a98172aace4, 0x86fb897116c87c35), // k=-196
    (0x9580869f0e7aac0e, 0xd45d35e6ae3d4da1), // k=-195
    (0xbae0a846d2195712, 0x8974836059cca10a), // k=-194
    (0xe998d258869facd7, 0x2bd1a438703fc94c), // k=-193
    (0x91ff83775423cc06, 0x7b6306a34627ddd0), // k=-192
    (0xb67f6455292cbf08, 0x1a3bc84c17b1d543), // k=-191
    (0xe41f3d6a7377eeca, 0x20caba5f1d9e4a94), // k=-190
    (0x8e938662882af53e, 0x547eb47b7282ee9d), // k=-189
    (0xb23867fb2a35b28d, 0xe99e619a4f23aa44), // k=-188
    (0xdec681f9f4c31f31, 0x6405fa00e2ec94d5), // k=-187
    (0x8b3c113c38f9f37e, 0xde83bc408dd3dd05), // k=-186
    (0xae0b158b4738705e, 0x9624ab50b148d446), // k=-185
    (0xd98ddaee19068c76, 0x3badd624dd9b0958), // k=-184
    (0x87f8a8d4cfa417c9, 0xe54ca5d70a80e5d7), // k=-183
    (0xa9f6d30a038d1dbc, 0x5e9fcf4ccd211f4d), // k=-182
    (0xd47487cc8470652b, 0x7647c32000696720), // k=-181
    (0x84c8d4dfd2c63f3b, 0x29ecd9f40041e074), // k=-180
    (0xa5fb0a17c777cf09, 0xf468107100525891), // k=-179
    (0xcf79cc9db955c2cc, 0x7182148d4066eeb5), // k=-178
    (0x81ac1fe293d599bf, 0xc6f14cd848405531), // k=-177
    (0xa21727db38cb002f, 0xb8ada00e5a506a7d), // k=-176
    (0xca9cf1d206fdc03b, 0xa6d90811f0e4851d), // k=-175
    (0xfd442e4688bd304a, 0x908f4a166d1da664), // k=-174
    (0x9e4a9cec15763e2e, 0x9a598e4e043287ff), // k=-173
    (0xc5dd44271ad3cdba, 0x40eff1e1853f29fe), // k=-172
    (0xf7549530e188c128, 0xd12bee59e68ef47d), // k=-171
    (0x9a94dd3e8cf578b9, 0x82bb74f8301958cf), // k=-170
    (0xc13a148e3032d6e7, 0xe36a52363c1faf02), // k=-169
    (0xf18899b1bc3f8ca1, 0xdc44e6c3cb279ac2), // k=-168
    (0x96f5600f15a7b7e5, 0x29ab103a5ef8c0ba), // k=-167
    (0xbcb2b812db11a5de, 0x7415d448f6b6f0e8), // k=-166
    (0xebdf661791d60f56, 0x111b495b3464ad22), // k=-165
    (0x936b9fcebb25c995, 0xcab10dd900beec35), // k=-164
    (0xb84687c269ef3bfb, 0x3d5d514f40eea743), // k=-163
    (0xe65829b3046b0afa, 0x0cb4a5a3112a5113), // k=-162
    (0x8ff71a0fe2c2e6dc, 0x47f0e785eaba72ac), // k=-161
    (0xb3f4e093db73a093, 0x59ed216765690f57), // k=-160
    (0xe0f218b8d25088b8, 0x306869c13ec3532d), // k=-159
    (0x8c974f7383725573, 0x1e414218c73a13fc), // k=-158
    (0xafbd2350644eeacf, 0xe5d1929ef90898fb), // k=-157
    (0xdbac6c247d62a583, 0xdf45f746b74abf3a), // k=-156
    (0x894bc396ce5da772, 0x6b8bba8c328eb784), // k=-155
    (0xab9eb47c81f5114f, 0x066ea92f3f326565), // k=-154
    (0xd686619ba27255a2, 0xc80a537b0efefebe), // k=-153
    (0x8613fd0145877585, 0xbd06742ce95f5f37), // k=-152
    (0xa798fc4196e952e7, 0x2c48113823b73705), // k=-151
    (0xd17f3b51fca3a7a0, 0xf75a15862ca504c6), // k=-150
    (0x82ef85133de648c4, 0x9a984d73dbe722fc), // k=-149
    (0xa3ab66580d5fdaf5, 0xc13e60d0d2e0ebbb), // k=-148
    (0xcc963fee10b7d1b3, 0x318df905079926a9), // k=-147
    (0xffbbcfe994e5c61f, 0xfdf17746497f7053), // k=-146
    (0x9fd561f1fd0f9bd3, 0xfeb6ea8bedefa634), // k=-145
    (0xc7caba6e7c5382c8, 0xfe64a52ee96b8fc1), // k=-144
    (0xf9bd690a1b68637b, 0x3dfdce7aa3c673b1), // k=-143
    (0x9c1661a651213e2d, 0x06bea10ca65c084f), // k=-142
    (0xc31bfa0fe5698db8, 0x486e494fcff30a63), // k=-141
    (0xf3e2f893dec3f126, 0x5a89dba3c3efccfb), // k=-140
    (0x986ddb5c6b3a76b7, 0xf89629465a75e01d), // k=-139
    (0xbe89523386091465, 0xf6bbb397f1135824), // k=-138
    (0xee2ba6c0678b597f, 0x746aa07ded582e2d), // k=-137
    (0x94db483840b717ef, 0xa8c2a44eb4571cdd), // k=-136
    (0xba121a4650e4ddeb, 0x92f34d62616ce414), // k=-135
    (0xe896a0d7e51e1566, 0x77b020baf9c81d18), // k=-134
    (0x915e2486ef32cd60, 0x0ace1474dc1d122f), // k=-133
    (0xb5b5ada8aaff80b8, 0x0d819992132456bb), // k=-132
    (0xe3231912d5bf60e6, 0x10e1fff697ed6c6a), // k=-131
    (0x8df5efabc5979c8f, 0xca8d3ffa1ef463c2), // k=-130
    (0xb1736b96b6fd83b3, 0xbd308ff8a6b17cb3), // k=-129
    (0xddd0467c64bce4a0, 0xac7cb3f6d05ddbdf), // k=-128
    (0x8aa22c0dbef60ee4, 0x6bcdf07a423aa96c), // k=-127
    (0xad4ab7112eb3929d, 0x86c16c98d2c953c7), // k=-126
    (0xd89d64d57a607744, 0xe871c7bf077ba8b8), // k=-125
    (0x87625f056c7c4a8b, 0x11471cd764ad4973), // k=-124
    (0xa93af6c6c79b5d2d, 0xd598e40d3dd89bd0), // k=-123
    (0xd389b47879823479, 0x4aff1d108d4ec2c4), // k=-122
    (0x843610cb4bf160cb, 0xcedf722a585139bb), // k=-121
    (0xa54394fe1eedb8fe, 0xc2974eb4ee658829), // k=-120
    (0xce947a3da6a9273e, 0x733d226229feea33), // k=-119
    (0x811ccc668829b887, 0x0806357d5a3f5260), // k=-118
    (0xa163ff802a3426a8, 0xca07c2dcb0cf26f8), // k=-117
    (0xc9bcff6034c13052, 0xfc89b393dd02f0b6), // k=-116
    (0xfc2c3f3841f17c67, 0xbbac2078d443ace3), // k=-115
    (0x9d9ba7832936edc0, 0xd54b944b84aa4c0e), // k=-114
    (0xc5029163f384a931, 0x0a9e795e65d4df12), // k=-113
    (0xf64335bcf065d37d, 0x4d4617b5ff4a16d6), // k=-112
    (0x99ea0196163fa42e, 0x504bced1bf8e4e46), // k=-111
    (0xc06481fb9bcf8d39, 0xe45ec2862f71e1d7), // k=-110
    (0xf07da27a82c37088, 0x5d767327bb4e5a4d), // k=-109
    (0x964e858c91ba2655, 0x3a6a07f8d510f870), // k=-108
    (0xbbe226efb628afea, 0x890489f70a55368c), // k=-107
    (0xeadab0aba3b2dbe5, 0x2b45ac74ccea842f), // k=-106
    (0x92c8ae6b464fc96f, 0x3b0b8bc90012929e), // k=-105
    (0xb77ada0617e3bbcb, 0x09ce6ebb40173745), // k=-104
    (0xe55990879ddcaabd, 0xcc420a6a101d0516), // k=-103
    (0x8f57fa54c2a9eab6, 0x9fa946824a12232e), // k=-102
    (0xb32df8e9f3546564, 0x47939822dc96abfa), // k=-101
    (0xdff9772470297ebd, 0x59787e2b93bc56f8), // k=-100
    (0x8bfbea76c619ef36, 0x57eb4edb3c55b65b), // k=-99
    (0xaefae51477a06b03, 0xede622920b6b23f2), // k=-98
    (0xdab99e59958885c4, 0xe95fab368e45ecee), // k=-97
    (0x88b402f7fd75539b, 0x11dbcb0218ebb415), // k=-96
    (0xaae103b5fcd2a881, 0xd652bdc29f26a11a), // k=-95
    (0xd59944a37c0752a2, 0x4be76d3346f04960), // k=-94
    (0x857fcae62d8493a5, 0x6f70a4400c562ddc), // k=-93
    (0xa6dfbd9fb8e5b88e, 0xcb4ccd500f6bb953), // k=-92
    (0xd097ad07a71f26b2, 0x7e2000a41346a7a8), // k=-91
    (0x825ecc24c873782f, 0x8ed400668c0c28c9), // k=-90
    (0xa2f67f2dfa90563b, 0x728900802f0f32fb), // k=-89
    (0xcbb41ef979346bca, 0x4f2b40a03ad2ffba), // k=-88
    (0xfea126b7d78186bc, 0xe2f610c84987bfa9), // k=-87
    (0x9f24b832e6b0f436, 0x0dd9ca7d2df4d7ca), // k=-86
    (0xc6ede63fa05d3143, 0x91503d1c79720dbc), // k=-85
    (0xf8a95fcf88747d94, 0x75a44c6397ce912b), // k=-84
    (0x9b69dbe1b548ce7c, 0xc986afbe3ee11abb), // k=-83
    (0xc24452da229b021b, 0xfbe85badce996169), // k=-82
    (0xf2d56790ab41c2a2, 0xfae27299423fb9c4), // k=-81
    (0x97c560ba6b0919a5, 0xdccd879fc967d41b), // k=-80
    (0xbdb6b8e905cb600f, 0x5400e987bbc1c921), // k=-79
    (0xed246723473e3813, 0x290123e9aab23b69), // k=-78
    (0x9436c0760c86e30b, 0xf9a0b6720aaf6522), // k=-77
    (0xb94470938fa89bce, 0xf808e40e8d5b3e6a), // k=-76
    (0xe7958cb87392c2c2, 0xb60b1d1230b20e05), // k=-75
    (0x90bd77f3483bb9b9, 0xb1c6f22b5e6f48c3), // k=-74
    (0xb4ecd5f01a4aa828, 0x1e38aeb6360b1af4), // k=-73
    (0xe2280b6c20dd5232, 0x25c6da63c38de1b1), // k=-72
    (0x8d590723948a535f, 0x579c487e5a38ad0f), // k=-71
    (0xb0af48ec79ace837, 0x2d835a9df0c6d852), // k=-70
    (0xdcdb1b2798182244, 0xf8e431456cf88e66), // k=-69
    (0x8a08f0f8bf0f156b, 0x1b8e9ecb641b5900), // k=-68
    (0xac8b2d36eed2dac5, 0xe272467e3d222f40), // k=-67
    (0xd7adf884aa879177, 0x5b0ed81dcc6abb10), // k=-66
    (0x86ccbb52ea94baea, 0x98e947129fc2b4ea), // k=-65
    (0xa87fea27a539e9a5, 0x3f2398d747b36225), // k=-64
    (0xd29fe4b18e88640e, 0x8eec7f0d19a03aae), // k=-63
    (0x83a3eeeef9153e89, 0x1953cf68300424ad), // k=-62
    (0xa48ceaaab75a8e2b, 0x5fa8c3423c052dd8), // k=-61
    (0xcdb02555653131b6, 0x3792f412cb06794e), // k=-60
    (0x808e17555f3ebf11, 0xe2bbd88bbee40bd1), // k=-59
    (0xa0b19d2ab70e6ed6, 0x5b6aceaeae9d0ec5), // k=-58
    (0xc8de047564d20a8b, 0xf245825a5a445276), // k=-57
    (0xfb158592be068d2e, 0xeed6e2f0f0d56713), // k=-56
    (0x9ced737bb6c4183d, 0x55464dd69685606c), // k=-55
    (0xc428d05aa4751e4c, 0xaa97e14c3c26b887), // k=-54
    (0xf53304714d9265df, 0xd53dd99f4b3066a9), // k=-53
    (0x993fe2c6d07b7fab, 0xe546a8038efe402a), // k=-52
    (0xbf8fdb78849a5f96, 0xde98520472bdd034), // k=-51
    (0xef73d256a5c0f77c, 0x963e66858f6d4441), // k=-50
    (0x95a8637627989aad, 0xdde7001379a44aa9), // k=-49
    (0xbb127c53b17ec159, 0x5560c018580d5d53), // k=-48
    (0xe9d71b689dde71af, 0xaab8f01e6e10b4a7), // k=-47
    (0x9226712162ab070d, 0xcab3961304ca70e9), // k=-46
    (0xb6b00d69bb55c8d1, 0x3d607b97c5fd0d23), // k=-45
    (0xe45c10c42a2b3b05, 0x8cb89a7db77c506b), // k=-44
    (0x8eb98a7a9a5b04e3, 0x77f3608e92adb243), // k=-43
    (0xb267ed1940f1c61c, 0x55f038b237591ed4), // k=-42
    (0xdf01e85f912e37a3, 0x6b6c46dec52f6689), // k=-41
    (0x8b61313bbabce2c6, 0x2323ac4b3b3da016), // k=-40
    (0xae397d8aa96c1b77, 0xabec975e0a0d081b), // k=-39
    (0xd9c7dced53c72255, 0x96e7bd358c904a22), // k=-38
    (0x881cea14545c7575, 0x7e50d64177da2e55), // k=-37
    (0xaa242499697392d2, 0xdde50bd1d5d0b9ea), // k=-36
    (0xd4ad2dbfc3d07787, 0x955e4ec64b44e865), // k=-35
    (0x84ec3c97da624ab4, 0xbd5af13bef0b113f), // k=-34
    (0xa6274bbdd0fadd61, 0xecb1ad8aeacdd58f), // k=-33
    (0xcfb11ead453994ba, 0x67de18eda5814af3), // k=-32
    (0x81ceb32c4b43fcf4, 0x80eacf948770ced8), // k=-31
    (0xa2425ff75e14fc31, 0xa1258379a94d028e), // k=-30
    (0xcad2f7f5359a3b3e, 0x096ee45813a04331), // k=-29
    (0xfd87b5f28300ca0d, 0x8bca9d6e188853fd), // k=-28
    (0x9e74d1b791e07e48, 0x775ea264cf55347e), // k=-27
    (0xc612062576589dda, 0x95364afe032a819e), // k=-26
    (0xf79687aed3eec551, 0x3a83ddbd83f52205), // k=-25
    (0x9abe14cd44753b52, 0xc4926a9672793543), // k=-24
    (0xc16d9a0095928a27, 0x75b7053c0f178294), // k=-23
    (0xf1c90080baf72cb1, 0x5324c68b12dd6339), // k=-22
    (0x971da05074da7bee, 0xd3f6fc16ebca5e04), // k=-21
    (0xbce5086492111aea, 0x88f4bb1ca6bcf585), // k=-20
    (0xec1e4a7db69561a5, 0x2b31e9e3d06c32e6), // k=-19
    (0x9392ee8e921d5d07, 0x3aff322e62439fd0), // k=-18
    (0xb877aa3236a4b449, 0x09befeb9fad487c3), // k=-17
    (0xe69594bec44de15b, 0x4c2ebe687989a9b4), // k=-16
    (0x901d7cf73ab0acd9, 0x0f9d37014bf60a11), // k=-15
    (0xb424dc35095cd80f, 0x538484c19ef38c95), // k=-14
    (0xe12e13424bb40e13, 0x2865a5f206b06fba), // k=-13
    (0x8cbccc096f5088cb, 0xf93f87b7442e45d4), // k=-12
    (0xafebff0bcb24aafe, 0xf78f69a51539d749), // k=-11
    (0xdbe6fecebdedd5be, 0xb573440e5a884d1c), // k=-10
    (0x89705f4136b4a597, 0x31680a88f8953031), // k=-9
    (0xabcc77118461cefc, 0xfdc20d2b36ba7c3e), // k=-8
    (0xd6bf94d5e57a42bc, 0x3d32907604691b4d), // k=-7
    (0x8637bd05af6c69b5, 0xa63f9a49c2c1b110), // k=-6
    (0xa7c5ac471b478423, 0x0fcf80dc33721d54), // k=-5
    (0xd1b71758e219652b, 0xd3c36113404ea4a9), // k=-4
    (0x83126e978d4fdf3b, 0x645a1cac083126ea), // k=-3
    (0xa3d70a3d70a3d70a, 0x3d70a3d70a3d70a4), // k=-2
    (0xcccccccccccccccc, 0xcccccccccccccccd), // k=-1
    (0x8000000000000000, 0x0000000000000000), // k=0
    (0xa000000000000000, 0x0000000000000000), // k=1
    (0xc800000000000000, 0x0000000000000000), // k=2
    (0xfa00000000000000, 0x0000000000000000), // k=3
    (0x9c40000000000000, 0x0000000000000000), // k=4
    (0xc350000000000000, 0x0000000000000000), // k=5
    (0xf424000000000000, 0x0000000000000000), // k=6
    (0x9896800000000000, 0x0000000000000000), // k=7
    (0xbebc200000000000, 0x0000000000000000), // k=8
    (0xee6b280000000000, 0x0000000000000000), // k=9
    (0x9502f90000000000, 0x0000000000000000), // k=10
    (0xba43b74000000000, 0x0000000000000000), // k=11
    (0xe8d4a51000000000, 0x0000000000000000), // k=12
    (0x9184e72a00000000, 0x0000000000000000), // k=13
    (0xb5e620f480000000, 0x0000000000000000), // k=14
    (0xe35fa931a0000000, 0x0000000000000000), // k=15
    (0x8e1bc9bf04000000, 0x0000000000000000), // k=16
    (0xb1a2bc2ec5000000, 0x0000000000000000), // k=17
    (0xde0b6b3a76400000, 0x0000000000000000), // k=18
    (0x8ac7230489e80000, 0x0000000000000000), // k=19
    (0xad78ebc5ac620000, 0x0000000000000000), // k=20
    (0xd8d726b7177a8000, 0x0000000000000000), // k=21
    (0x878678326eac9000, 0x0000000000000000), // k=22
    (0xa968163f0a57b400, 0x0000000000000000), // k=23
    (0xd3c21bcecceda100, 0x0000000000000000), // k=24
    (0x84595161401484a0, 0x0000000000000000), // k=25
    (0xa56fa5b99019a5c8, 0x0000000000000000), // k=26
    (0xcecb8f27f4200f3a, 0x0000000000000000), // k=27
    (0x813f3978f8940984, 0x4000000000000000), // k=28
    (0xa18f07d736b90be5, 0x5000000000000000), // k=29
    (0xc9f2c9cd04674ede, 0xa400000000000000), // k=30
    (0xfc6f7c4045812296, 0x4d00000000000000), // k=31
    (0x9dc5ada82b70b59d, 0xf020000000000000), // k=32
    (0xc5371912364ce305, 0x6c28000000000000), // k=33
    (0xf684df56c3e01bc6, 0xc732000000000000), // k=34
    (0x9a130b963a6c115c, 0x3c7f400000000000), // k=35
    (0xc097ce7bc90715b3, 0x4b9f100000000000), // k=36
    (0xf0bdc21abb48db20, 0x1e86d40000000000), // k=37
    (0x96769950b50d88f4, 0x1314448000000000), // k=38
    (0xbc143fa4e250eb31, 0x17d955a000000000), // k=39
    (0xeb194f8e1ae525fd, 0x5dcfab0800000000), // k=40
    (0x92efd1b8d0cf37be, 0x5aa1cae500000000), // k=41
    (0xb7abc627050305ad, 0xf14a3d9e40000000), // k=42
    (0xe596b7b0c643c719, 0x6d9ccd05d0000000), // k=43
    (0x8f7e32ce7bea5c6f, 0xe4820023a2000000), // k=44
    (0xb35dbf821ae4f38b, 0xdda2802c8a800000), // k=45
    (0xe0352f62a19e306e, 0xd50b2037ad200000), // k=46
    (0x8c213d9da502de45, 0x4526f422cc340000), // k=47
    (0xaf298d050e4395d6, 0x9670b12b7f410000), // k=48
    (0xdaf3f04651d47b4c, 0x3c0cdd765f114000), // k=49
    (0x88d8762bf324cd0f, 0xa5880a69fb6ac800), // k=50
    (0xab0e93b6efee0053, 0x8eea0d047a457a00), // k=51
    (0xd5d238a4abe98068, 0x72a4904598d6d880), // k=52
    (0x85a36366eb71f041, 0x47a6da2b7f864750), // k=53
    (0xa70c3c40a64e6c51, 0x999090b65f67d924), // k=54
    (0xd0cf4b50cfe20765, 0xfff4b4e3f741cf6d), // k=55
    (0x82818f1281ed449f, 0xbff8f10e7a8921a5), // k=56
    (0xa321f2d7226895c7, 0xaff72d52192b6a0e), // k=57
    (0xcbea6f8ceb02bb39, 0x9bf4f8a69f764491), // k=58
    (0xfee50b7025c36a08, 0x02f236d04753d5b5), // k=59
    (0x9f4f2726179a2245, 0x01d762422c946591), // k=60
    (0xc722f0ef9d80aad6, 0x424d3ad2b7b97ef6), // k=61
    (0xf8ebad2b84e0d58b, 0xd2e0898765a7deb3), // k=62
    (0x9b934c3b330c8577, 0x63cc55f49f88eb30), // k=63
    (0xc2781f49ffcfa6d5, 0x3cbf6b71c76b25fc), // k=64
    (0xf316271c7fc3908a, 0x8bef464e3945ef7b), // k=65
    (0x97edd871cfda3a56, 0x97758bf0e3cbb5ad), // k=66
    (0xbde94e8e43d0c8ec, 0x3d52eeed1cbea318), // k=67
    (0xed63a231d4c4fb27, 0x4ca7aaa863ee4bde), // k=68
    (0x945e455f24fb1cf8, 0x8fe8caa93e74ef6b), // k=69
    (0xb975d6b6ee39e436, 0xb3e2fd538e122b45), // k=70
    (0xe7d34c64a9c85d44, 0x60dbbca87196b617), // k=71
    (0x90e40fbeea1d3a4a, 0xbc8955e946fe31ce), // k=72
    (0xb51d13aea4a488dd, 0x6babab6398bdbe42), // k=73
    (0xe264589a4dcdab14, 0xc696963c7eed2dd2), // k=74
    (0x8d7eb76070a08aec, 0xfc1e1de5cf543ca3), // k=75
    (0xb0de65388cc8ada8, 0x3b25a55f43294bcc), // k=76
    (0xdd15fe86affad912, 0x49ef0eb713f39ebf), // k=77
    (0x8a2dbf142dfcc7ab, 0x6e3569326c784338), // k=78
    (0xacb92ed9397bf996, 0x49c2c37f07965405), // k=79
    (0xd7e77a8f87daf7fb, 0xdc33745ec97be907), // k=80
    (0x86f0ac99b4e8dafd, 0x69a028bb3ded71a4), // k=81
    (0xa8acd7c0222311bc, 0xc40832ea0d68ce0d), // k=82
    (0xd2d80db02aabd62b, 0xf50a3fa490c30191), // k=83
    (0x83c7088e1aab65db, 0x792667c6da79e0fb), // k=84
    (0xa4b8cab1a1563f52, 0x577001b891185939), // k=85
    (0xcde6fd5e09abcf26, 0xed4c0226b55e6f87), // k=86
    (0x80b05e5ac60b6178, 0x544f8158315b05b5), // k=87
    (0xa0dc75f1778e39d6, 0x696361ae3db1c722), // k=88
    (0xc913936dd571c84c, 0x03bc3a19cd1e38ea), // k=89
    (0xfb5878494ace3a5f, 0x04ab48a04065c724), // k=90
    (0x9d174b2dcec0e47b, 0x62eb0d64283f9c77), // k=91
    (0xc45d1df942711d9a, 0x3ba5d0bd324f8395), // k=92
    (0xf5746577930d6500, 0xca8f44ec7ee3647a), // k=93
    (0x9968bf6abbe85f20, 0x7e998b13cf4e1ecc), // k=94
    (0xbfc2ef456ae276e8, 0x9e3fedd8c321a67f), // k=95
    (0xefb3ab16c59b14a2, 0xc5cfe94ef3ea101f), // k=96
    (0x95d04aee3b80ece5, 0xbba1f1d158724a13), // k=97
    (0xbb445da9ca61281f, 0x2a8a6e45ae8edc98), // k=98
    (0xea1575143cf97226, 0xf52d09d71a3293be), // k=99
    (0x924d692ca61be758, 0x593c2626705f9c57), // k=100
    (0xb6e0c377cfa2e12e, 0x6f8b2fb00c77836d), // k=101
    (0xe498f455c38b997a, 0x0b6dfb9c0f956448), // k=102
    (0x8edf98b59a373fec, 0x4724bd4189bd5ead), // k=103
    (0xb2977ee300c50fe7, 0x58edec91ec2cb658), // k=104
    (0xdf3d5e9bc0f653e1, 0x2f2967b66737e3ee), // k=105
    (0x8b865b215899f46c, 0xbd79e0d20082ee75), // k=106
    (0xae67f1e9aec07187, 0xecd8590680a3aa12), // k=107
    (0xda01ee641a708de9, 0xe80e6f4820cc9496), // k=108
    (0x884134fe908658b2, 0x3109058d147fdcde), // k=109
    (0xaa51823e34a7eede, 0xbd4b46f0599fd416), // k=110
    (0xd4e5e2cdc1d1ea96, 0x6c9e18ac7007c91b), // k=111
    (0x850fadc09923329e, 0x03e2cf6bc604ddb1), // k=112
    (0xa6539930bf6bff45, 0x84db8346b786151d), // k=113
    (0xcfe87f7cef46ff16, 0xe612641865679a64), // k=114
    (0x81f14fae158c5f6e, 0x4fcb7e8f3f60c07f), // k=115
    (0xa26da3999aef7749, 0xe3be5e330f38f09e), // k=116
    (0xcb090c8001ab551c, 0x5cadf5bfd3072cc6), // k=117
    (0xfdcb4fa002162a63, 0x73d9732fc7c8f7f7), // k=118
    (0x9e9f11c4014dda7e, 0x2867e7fddcdd9afb), // k=119
    (0xc646d63501a1511d, 0xb281e1fd541501b9), // k=120
    (0xf7d88bc24209a565, 0x1f225a7ca91a4227), // k=121
    (0x9ae757596946075f, 0x3375788de9b06959), // k=122
    (0xc1a12d2fc3978937, 0x0052d6b1641c83af), // k=123
    (0xf209787bb47d6b84, 0xc0678c5dbd23a49b), // k=124
    (0x9745eb4d50ce6332, 0xf840b7ba963646e1), // k=125
    (0xbd176620a501fbff, 0xb650e5a93bc3d899), // k=126
    (0xec5d3fa8ce427aff, 0xa3e51f138ab4cebf), // k=127
    (0x93ba47c980e98cdf, 0xc66f336c36b10138), // k=128
    (0xb8a8d9bbe123f017, 0xb80b0047445d4185), // k=129
    (0xe6d3102ad96cec1d, 0xa60dc059157491e6), // k=130
    (0x9043ea1ac7e41392, 0x87c89837ad68db30), // k=131
    (0xb454e4a179dd1877, 0x29babe4598c311fc), // k=132
    (0xe16a1dc9d8545e94, 0xf4296dd6fef3d67b), // k=133
    (0x8ce2529e2734bb1d, 0x1899e4a65f58660d), // k=134
    (0xb01ae745b101e9e4, 0x5ec05dcff72e7f90), // k=135
    (0xdc21a1171d42645d, 0x76707543f4fa1f74), // k=136
    (0x899504ae72497eba, 0x6a06494a791c53a9), // k=137
    (0xabfa45da0edbde69, 0x0487db9d17636893), // k=138
    (0xd6f8d7509292d603, 0x45a9d2845d3c42b7), // k=139
    (0x865b86925b9bc5c2, 0x0b8a2392ba45a9b3), // k=140
    (0xa7f26836f282b732, 0x8e6cac7768d7141f), // k=141
    (0xd1ef0244af2364ff, 0x3207d795430cd927), // k=142
    (0x8335616aed761f1f, 0x7f44e6bd49e807b9), // k=143
    (0xa402b9c5a8d3a6e7, 0x5f16206c9c6209a7), // k=144
    (0xcd036837130890a1, 0x36dba887c37a8c10), // k=145
    (0x802221226be55a64, 0xc2494954da2c978a), // k=146
    (0xa02aa96b06deb0fd, 0xf2db9baa10b7bd6d), // k=147
    (0xc83553c5c8965d3d, 0x6f92829494e5acc8), // k=148
    (0xfa42a8b73abbf48c, 0xcb772339ba1f17fa), // k=149
    (0x9c69a97284b578d7, 0xff2a760414536efc), // k=150
    (0xc38413cf25e2d70d, 0xfef5138519684abb), // k=151
    (0xf46518c2ef5b8cd1, 0x7eb258665fc25d6a), // k=152
    (0x98bf2f79d5993802, 0xef2f773ffbd97a62), // k=153
    (0xbeeefb584aff8603, 0xaafb550ffacfd8fb), // k=154
    (0xeeaaba2e5dbf6784, 0x95ba2a53f983cf39), // k=155
    (0x952ab45cfa97a0b2, 0xdd945a747bf26184), // k=156
    (0xba756174393d88df, 0x94f971119aeef9e5), // k=157
    (0xe912b9d1478ceb17, 0x7a37cd5601aab85e), // k=158
    (0x91abb422ccb812ee, 0xac62e055c10ab33b), // k=159
    (0xb616a12b7fe617aa, 0x577b986b314d600a), // k=160
    (0xe39c49765fdf9d94, 0xed5a7e85fda0b80c), // k=161
    (0x8e41ade9fbebc27d, 0x14588f13be847308), // k=162
    (0xb1d219647ae6b31c, 0x596eb2d8ae258fc9), // k=163
    (0xde469fbd99a05fe3, 0x6fca5f8ed9aef3bc), // k=164
    (0x8aec23d680043bee, 0x25de7bb9480d5855), // k=165
    (0xada72ccc20054ae9, 0xaf561aa79a10ae6b), // k=166
    (0xd910f7ff28069da4, 0x1b2ba1518094da05), // k=167
    (0x87aa9aff79042286, 0x90fb44d2f05d0843), // k=168
    (0xa99541bf57452b28, 0x353a1607ac744a54), // k=169
    (0xd3fa922f2d1675f2, 0x42889b8997915ce9), // k=170
    (0x847c9b5d7c2e09b7, 0x69956135febada12), // k=171
    (0xa59bc234db398c25, 0x43fab9837e699096), // k=172
    (0xcf02b2c21207ef2e, 0x94f967e45e03f4bc), // k=173
    (0x8161afb94b44f57d, 0x1d1be0eebac278f6), // k=174
    (0xa1ba1ba79e1632dc, 0x6462d92a69731733), // k=175
    (0xca28a291859bbf93, 0x7d7b8f7503cfdcff), // k=176
    (0xfcb2cb35e702af78, 0x5cda735244c3d43f), // k=177
    (0x9defbf01b061adab, 0x3a0888136afa64a8), // k=178
    (0xc56baec21c7a1916, 0x088aaa1845b8fdd1), // k=179
    (0xf6c69a72a3989f5b, 0x8aad549e57273d46), // k=180
    (0x9a3c2087a63f6399, 0x36ac54e2f678864c), // k=181
    (0xc0cb28a98fcf3c7f, 0x84576a1bb416a7de), // k=182
    (0xf0fdf2d3f3c30b9f, 0x656d44a2a11c51d6), // k=183
    (0x969eb7c47859e743, 0x9f644ae5a4b1b326), // k=184
    (0xbc4665b596706114, 0x873d5d9f0dde1fef), // k=185
    (0xeb57ff22fc0c7959, 0xa90cb506d155a7eb), // k=186
    (0x9316ff75dd87cbd8, 0x09a7f12442d588f3), // k=187
    (0xb7dcbf5354e9bece, 0x0c11ed6d538aeb30), // k=188
    (0xe5d3ef282a242e81, 0x8f1668c8a86da5fb), // k=189
    (0x8fa475791a569d10, 0xf96e017d694487bd), // k=190
    (0xb38d92d760ec4455, 0x37c981dcc395a9ad), // k=191
    (0xe070f78d3927556a, 0x85bbe253f47b1418), // k=192
    (0x8c469ab843b89562, 0x93956d7478ccec8f), // k=193
    (0xaf58416654a6babb, 0x387ac8d1970027b3), // k=194
    (0xdb2e51bfe9d0696a, 0x06997b05fcc0319f), // k=195
    (0x88fcf317f22241e2, 0x441fece3bdf81f04), // k=196
    (0xab3c2fddeeaad25a, 0xd527e81cad7626c4), // k=197
    (0xd60b3bd56a5586f1, 0x8a71e223d8d3b075), // k=198
    (0x85c7056562757456, 0xf6872d5667844e4a), // k=199
    (0xa738c6bebb12d16c, 0xb428f8ac016561dc), // k=200
    (0xd106f86e69d785c7, 0xe13336d701beba53), // k=201
    (0x82a45b450226b39c, 0xecc0024661173474), // k=202
    (0xa34d721642b06084, 0x27f002d7f95d0191), // k=203
    (0xcc20ce9bd35c78a5, 0x31ec038df7b441f5), // k=204
    (0xff290242c83396ce, 0x7e67047175a15272), // k=205
    (0x9f79a169bd203e41, 0x0f0062c6e984d387), // k=206
    (0xc75809c42c684dd1, 0x52c07b78a3e60869), // k=207
    (0xf92e0c3537826145, 0xa7709a56ccdf8a83), // k=208
    (0x9bbcc7a142b17ccb, 0x88a66076400bb692), // k=209
    (0xc2abf989935ddbfe, 0x6acff893d00ea436), // k=210
    (0xf356f7ebf83552fe, 0x0583f6b8c4124d44), // k=211
    (0x98165af37b2153de, 0xc3727a337a8b704b), // k=212
    (0xbe1bf1b059e9a8d6, 0x744f18c0592e4c5d), // k=213
    (0xeda2ee1c7064130c, 0x1162def06f79df74), // k=214
    (0x9485d4d1c63e8be7, 0x8addcb5645ac2ba9), // k=215
    (0xb9a74a0637ce2ee1, 0x6d953e2bd7173693), // k=216
    (0xe8111c87c5c1ba99, 0xc8fa8db6ccdd0438), // k=217
    (0x910ab1d4db9914a0, 0x1d9c9892400a22a3), // k=218
    (0xb54d5e4a127f59c8, 0x2503beb6d00cab4c), // k=219
    (0xe2a0b5dc971f303a, 0x2e44ae64840fd61e), // k=220
    (0x8da471a9de737e24, 0x5ceaecfed289e5d3), // k=221
    (0xb10d8e1456105dad, 0x7425a83e872c5f48), // k=222
    (0xdd50f1996b947518, 0xd12f124e28f7771a), // k=223
    (0x8a5296ffe33cc92f, 0x82bd6b70d99aaa70), // k=224
    (0xace73cbfdc0bfb7b, 0x636cc64d1001550c), // k=225
    (0xd8210befd30efa5a, 0x3c47f7e05401aa4f), // k=226
    (0x8714a775e3e95c78, 0x65acfaec34810a72), // k=227
    (0xa8d9d1535ce3b396, 0x7f1839a741a14d0e), // k=228
    (0xd31045a8341ca07c, 0x1ede48111209a051), // k=229
    (0x83ea2b892091e44d, 0x934aed0aab460433), // k=230
    (0xa4e4b66b68b65d60, 0xf81da84d56178540), // k=231
    (0xce1de40642e3f4b9, 0x36251260ab9d668f), // k=232
    (0x80d2ae83e9ce78f3, 0xc1d72b7c6b42601a), // k=233
    (0xa1075a24e4421730, 0xb24cf65b8612f820), // k=234
    (0xc94930ae1d529cfc, 0xdee033f26797b628), // k=235
    (0xfb9b7cd9a4a7443c, 0x169840ef017da3b2), // k=236
    (0x9d412e0806e88aa5, 0x8e1f289560ee864f), // k=237
    (0xc491798a08a2ad4e, 0xf1a6f2bab92a27e3), // k=238
    (0xf5b5d7ec8acb58a2, 0xae10af696774b1dc), // k=239
    (0x9991a6f3d6bf1765, 0xacca6da1e0a8ef2a), // k=240
    (0xbff610b0cc6edd3f, 0x17fd090a58d32af4), // k=241
    (0xeff394dcff8a948e, 0xddfc4b4cef07f5b1), // k=242
    (0x95f83d0a1fb69cd9, 0x4abdaf101564f98f), // k=243
    (0xbb764c4ca7a4440f, 0x9d6d1ad41abe37f2), // k=244
    (0xea53df5fd18d5513, 0x84c86189216dc5ee), // k=245
    (0x92746b9be2f8552c, 0x32fd3cf5b4e49bb5), // k=246
    (0xb7118682dbb66a77, 0x3fbc8c33221dc2a2), // k=247
    (0xe4d5e82392a40515, 0x0fabaf3feaa5334b), // k=248
    (0x8f05b1163ba6832d, 0x29cb4d87f2a7400f), // k=249
    (0xb2c71d5bca9023f8, 0x743e20e9ef511013), // k=250
    (0xdf78e4b2bd342cf6, 0x914da9246b255417), // k=251
    (0x8bab8eefb6409c1a, 0x1ad089b6c2f7548f), // k=252
    (0xae9672aba3d0c320, 0xa184ac2473b529b2), // k=253
    (0xda3c0f568cc4f3e8, 0xc9e5d72d90a2741f), // k=254
    (0x8865899617fb1871, 0x7e2fa67c7a658893), // k=255
    (0xaa7eebfb9df9de8d, 0xddbb901b98feeab8), // k=256
    (0xd51ea6fa85785631, 0x552a74227f3ea566), // k=257
    (0x8533285c936b35de, 0xd53a88958f872760), // k=258
    (0xa67ff273b8460356, 0x8a892abaf368f138), // k=259
    (0xd01fef10a657842c, 0x2d2b7569b0432d86), // k=260
    (0x8213f56a67f6b29b, 0x9c3b29620e29fc74), // k=261
    (0xa298f2c501f45f42, 0x8349f3ba91b47b90), // k=262
    (0xcb3f2f7642717713, 0x241c70a936219a74), // k=263
    (0xfe0efb53d30dd4d7, 0xed238cd383aa0111), // k=264
    (0x9ec95d1463e8a506, 0xf4363804324a40ab), // k=265
    (0xc67bb4597ce2ce48, 0xb143c6053edcd0d6), // k=266
    (0xf81aa16fdc1b81da, 0xdd94b7868e94050b), // k=267
    (0x9b10a4e5e9913128, 0xca7cf2b4191c8327), // k=268
    (0xc1d4ce1f63f57d72, 0xfd1c2f611f63a3f1), // k=269
    (0xf24a01a73cf2dccf, 0xbc633b39673c8ced), // k=270
    (0x976e41088617ca01, 0xd5be0503e085d814), // k=271
    (0xbd49d14aa79dbc82, 0x4b2d8644d8a74e19), // k=272
    (0xec9c459d51852ba2, 0xddf8e7d60ed1219f), // k=273
    (0x93e1ab8252f33b45, 0xcabb90e5c942b504), // k=274
    (0xb8da1662e7b00a17, 0x3d6a751f3b936244), // k=275
    (0xe7109bfba19c0c9d, 0x0cc512670a783ad5), // k=276
    (0x906a617d450187e2, 0x27fb2b80668b24c6), // k=277
    (0xb484f9dc9641e9da, 0xb1f9f660802dedf7), // k=278
    (0xe1a63853bbd26451, 0x5e7873f8a0396974), // k=279
    (0x8d07e33455637eb2, 0xdb0b487b6423e1e9), // k=280
    (0xb049dc016abc5e5f, 0x91ce1a9a3d2cda63), // k=281
    (0xdc5c5301c56b75f7, 0x7641a140cc7810fc), // k=282
    (0x89b9b3e11b6329ba, 0xa9e904c87fcb0a9e), // k=283
    (0xac2820d9623bf429, 0x546345fa9fbdcd45), // k=284
    (0xd732290fbacaf133, 0xa97c177947ad4096), // k=285
    (0x867f59a9d4bed6c0, 0x49ed8eabcccc485e), // k=286
    (0xa81f301449ee8c70, 0x5c68f256bfff5a75), // k=287
    (0xd226fc195c6a2f8c, 0x73832eec6fff3112), // k=288
    (0x83585d8fd9c25db7, 0xc831fd53c5ff7eac), // k=289
    (0xa42e74f3d032f525, 0xba3e7ca8b77f5e56), // k=290
    (0xcd3a1230c43fb26f, 0x28ce1bd2e55f35ec), // k=291
    (0x80444b5e7aa7cf85, 0x7980d163cf5b81b4), // k=292
    (0xa0555e361951c366, 0xd7e105bcc3326220), // k=293
    (0xc86ab5c39fa63440, 0x8dd9472bf3fefaa8), // k=294
    (0xfa856334878fc150, 0xb14f98f6f0feb952), // k=295
    (0x9c935e00d4b9d8d2, 0x6ed1bf9a569f33d4), // k=296
    (0xc3b8358109e84f07, 0x0a862f80ec4700c9), // k=297
    (0xf4a642e14c6262c8, 0xcd27bb612758c0fb), // k=298
    (0x98e7e9cccfbd7dbd, 0x8038d51cb897789d), // k=299
    (0xbf21e44003acdd2c, 0xe0470a63e6bd56c4), // k=300
    (0xeeea5d5004981478, 0x1858ccfce06cac75), // k=301
    (0x95527a5202df0ccb, 0x0f37801e0c43ebc9), // k=302
    (0xbaa718e68396cffd, 0xd30560258f54e6bb), // k=303
    (0xe950df20247c83fd, 0x47c6b82ef32a206a), // k=304
    (0x91d28b7416cdd27e, 0x4cdc331d57fa5442), // k=305
    (0xb6472e511c81471d, 0xe0133fe4adf8e953), // k=306
    (0xe3d8f9e563a198e5, 0x58180fddd97723a7), // k=307
    (0x8e679c2f5e44ff8f, 0x570f09eaa7ea7649), // k=308
    (0xb201833b35d63f73, 0x2cd2cc6551e513db), // k=309
    (0xde81e40a034bcf4f, 0xf8077f7ea65e58d2), // k=310
    (0x8b112e86420f6191, 0xfb04afaf27faf783), // k=311
    (0xadd57a27d29339f6, 0x79c5db9af1f9b564), // k=312
    (0xd94ad8b1c7380874, 0x18375281ae7822bd), // k=313
    (0x87cec76f1c830548, 0x8f2293910d0b15b6), // k=314
    (0xa9c2794ae3a3c69a, 0xb2eb3875504ddb23), // k=315
    (0xd433179d9c8cb841, 0x5fa60692a46151ec), // k=316
    (0x849feec281d7f328, 0xdbc7c41ba6bcd334), // k=317
    (0xa5c7ea73224deff3, 0x12b9b522906c0801), // k=318
    (0xcf39e50feae16bef, 0xd768226b34870a01), // k=319
    (0x81842f29f2cce375, 0xe6a1158300d46641), // k=320
    (0xa1e53af46f801c53, 0x60495ae3c1097fd1), // k=321
    (0xca5e89b18b602368, 0x385bb19cb14bdfc5), // k=322
    (0xfcf62c1dee382c42, 0x46729e03dd9ed7b6), // k=323
    (0x9e19db92b4e31ba9, 0x6c07a2c26a8346d2), // k=324
    (0xc5a05277621be293, 0xc7098b7305241886), // k=325
    (0xf70867153aa2db38, 0xb8cbee4fc66d1ea8), // k=326
];

const PHI32_MIN_K: i32 = -31;
const PHI32_MAX_K: i32 = 46;

/// Precomputed 64-bit ceiling power-of-10 multipliers `ceil(10^k * 2^(63 - floor(k * log2(10))))`
/// for `k in -31..=46` (78 entries = 624 B).
#[rustfmt::skip]
static PHI32: [u64; 78] = [
    0x81ceb32c4b43fcf5, // k=-31
    0xa2425ff75e14fc32, // k=-30
    0xcad2f7f5359a3b3f, // k=-29
    0xfd87b5f28300ca0e, // k=-28
    0x9e74d1b791e07e49, // k=-27
    0xc612062576589ddb, // k=-26
    0xf79687aed3eec552, // k=-25
    0x9abe14cd44753b53, // k=-24
    0xc16d9a0095928a28, // k=-23
    0xf1c90080baf72cb2, // k=-22
    0x971da05074da7bef, // k=-21
    0xbce5086492111aeb, // k=-20
    0xec1e4a7db69561a6, // k=-19
    0x9392ee8e921d5d08, // k=-18
    0xb877aa3236a4b44a, // k=-17
    0xe69594bec44de15c, // k=-16
    0x901d7cf73ab0acda, // k=-15
    0xb424dc35095cd810, // k=-14
    0xe12e13424bb40e14, // k=-13
    0x8cbccc096f5088cc, // k=-12
    0xafebff0bcb24aaff, // k=-11
    0xdbe6fecebdedd5bf, // k=-10
    0x89705f4136b4a598, // k=-9
    0xabcc77118461cefd, // k=-8
    0xd6bf94d5e57a42bd, // k=-7
    0x8637bd05af6c69b6, // k=-6
    0xa7c5ac471b478424, // k=-5
    0xd1b71758e219652c, // k=-4
    0x83126e978d4fdf3c, // k=-3
    0xa3d70a3d70a3d70b, // k=-2
    0xcccccccccccccccd, // k=-1
    0x8000000000000000, // k=0
    0xa000000000000000, // k=1
    0xc800000000000000, // k=2
    0xfa00000000000000, // k=3
    0x9c40000000000000, // k=4
    0xc350000000000000, // k=5
    0xf424000000000000, // k=6
    0x9896800000000000, // k=7
    0xbebc200000000000, // k=8
    0xee6b280000000000, // k=9
    0x9502f90000000000, // k=10
    0xba43b74000000000, // k=11
    0xe8d4a51000000000, // k=12
    0x9184e72a00000000, // k=13
    0xb5e620f480000000, // k=14
    0xe35fa931a0000000, // k=15
    0x8e1bc9bf04000000, // k=16
    0xb1a2bc2ec5000000, // k=17
    0xde0b6b3a76400000, // k=18
    0x8ac7230489e80000, // k=19
    0xad78ebc5ac620000, // k=20
    0xd8d726b7177a8000, // k=21
    0x878678326eac9000, // k=22
    0xa968163f0a57b400, // k=23
    0xd3c21bcecceda100, // k=24
    0x84595161401484a0, // k=25
    0xa56fa5b99019a5c8, // k=26
    0xcecb8f27f4200f3a, // k=27
    0x813f3978f8940985, // k=28
    0xa18f07d736b90be6, // k=29
    0xc9f2c9cd04674edf, // k=30
    0xfc6f7c4045812297, // k=31
    0x9dc5ada82b70b59e, // k=32
    0xc5371912364ce306, // k=33
    0xf684df56c3e01bc7, // k=34
    0x9a130b963a6c115d, // k=35
    0xc097ce7bc90715b4, // k=36
    0xf0bdc21abb48db21, // k=37
    0x96769950b50d88f5, // k=38
    0xbc143fa4e250eb32, // k=39
    0xeb194f8e1ae525fe, // k=40
    0x92efd1b8d0cf37bf, // k=41
    0xb7abc627050305ae, // k=42
    0xe596b7b0c643c71a, // k=43
    0x8f7e32ce7bea5c70, // k=44
    0xb35dbf821ae4f38c, // k=45
    0xe0352f62a19e306f, // k=46
];

const INV5_8: u64 = 0xc767074b22e90e21;
const INV5_4: u64 = 0xd288ce703afb7e91;
const INV5_2: u64 = 0x8f5c28f5c28f5c29;
const INV5_1: u64 = 0xcccccccccccccccd;

#[inline(always)]
const fn floor_log10_pow2(e: i32) -> i32 {
    (e * 1_262_611) >> 22
}

#[inline(always)]
const fn floor_log10_pow2_minus_log10_4_over_3(e: i32) -> i32 {
    (e * 1_262_611 - 524_031) >> 22
}

#[inline(always)]
const fn floor_log2_pow10(k: i32) -> i32 {
    (k * 1_741_647) >> 19
}

/// Strip all trailing decimal zeros from a nonzero `u64` using exact modular
/// inverse divisibility checks (Granlund-Montgomery / Dragonbox).
#[inline(always)]
fn remove_trailing_zeros_u64(mut n: u64, mut exp10: i32) -> (u64, i32) {
    debug_assert!(n != 0);
    // Strip 8 zeros at a time (at most twice for <= 17 digits).
    loop {
        let q = n.wrapping_mul(INV5_8).rotate_right(8);
        if q <= u64::MAX / 100_000_000 {
            n = q;
            exp10 += 8;
        } else {
            break;
        }
    }
    if n >= 10_000 {
        let q = n.wrapping_mul(INV5_4).rotate_right(4);
        if q <= u64::MAX / 10_000 {
            n = q;
            exp10 += 4;
        }
    }
    if n >= 100 {
        let q = n.wrapping_mul(INV5_2).rotate_right(2);
        if q <= u64::MAX / 100 {
            n = q;
            exp10 += 2;
        }
    }
    if n >= 10 {
        let q = n.wrapping_mul(INV5_1).rotate_right(1);
        if q <= u64::MAX / 10 {
            n = q;
            exp10 += 1;
        }
    }
    (n, exp10)
}

/// Extract `(integer_part, is_exact_int)` from a 192-bit product `(sum_mid, low64)`.
#[inline(always)]
fn unpack192(sum_mid: u128, low64: u64, m: u64, shift_in_sum_mid: u32, frac_mask: u128) -> (u64, bool) {
    let ip = (sum_mid >> shift_in_sum_mid) as u64;
    let is_int = (sum_mid & frac_mask) == 0 && low64 < m;
    (ip, is_int)
}

/// Compute shortest round-trip `(significand, exp10)` for finite nonzero `f64`
/// (value = `(-1)^sign * significand * 10^exp10`, with trailing zeros stripped).
///
/// Uses the single-wide-multiply reformulation (Żmij/Dragonbox): computes
/// `mc * phi` once (or via pure bit-shift when `shorter == true`) and obtains
/// the lower/upper interval endpoints by 192-bit subtraction/addition of `phi`.
#[inline]
pub fn dragonbox_f64_parts(v: f64) -> (u64, i32) {
    let bits = v.to_bits();
    let exp_bits = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    debug_assert!(exp_bits != 0x7ff && (exp_bits != 0 || frac != 0));

    let (fc, e2) = if exp_bits != 0 {
        ((1u64 << 52) | frac, exp_bits - 1075)
    } else {
        (frac, -1074)
    };

    let shorter = frac == 0 && exp_bits > 1;
    let include_bounds = (fc & 1) == 0;

    let (k, e_base, ml, mc, mr) = if shorter {
        (
            2 - floor_log10_pow2_minus_log10_4_over_3(e2),
            e2 - 2,
            4 * fc - 1,
            4 * fc,
            4 * fc + 2,
        )
    } else {
        (
            2 - floor_log10_pow2(e2),
            e2 - 1,
            2 * fc - 1,
            2 * fc,
            2 * fc + 1,
        )
    };

    let sk = floor_log2_pow10(k);
    let shift_in_sum_mid = (63 - sk - e_base) as u32;
    let frac_mask = (1u128 << shift_in_sum_mid) - 1;
    debug_assert!(k >= PHI64_MIN_K && k <= PHI64_MAX_K);
    let (phi_hi, phi_lo) = PHI64[(k - PHI64_MIN_K) as usize];

    // Single 128x64 -> 192 multiply for `mc * phi` (0 multiplies in shorter case since mc = 2^54).
    let (c_mid, c_low) = if shorter {
        let p0 = (phi_lo as u128) << 54;
        (((phi_hi as u128) << 54) | (p0 >> 64), p0 as u64)
    } else {
        let m128 = mc as u128;
        let p1 = m128 * (phi_hi as u128);
        let p0 = m128 * (phi_lo as u128);
        (p1 + (p0 >> 64), p0 as u64)
    };

    // Lower endpoint: `ml * phi = mc * phi - phi`.
    let (x_low, x_borrow) = c_low.overflowing_sub(phi_lo);
    let x_mid = c_mid - (phi_hi as u128) - (x_borrow as u128);
    let (xi_fl, x_int) = unpack192(x_mid, x_low, ml, shift_in_sum_mid, frac_mask);
    let xi = if include_bounds && x_int { xi_fl } else { xi_fl + 1 };

    // Upper endpoint: `mr * phi = mc * phi + phi` (regular) or `+ 2*phi` (shorter).
    let (z_mid, z_low) = if shorter {
        let phi2_lo = phi_lo.wrapping_shl(1);
        let phi2_hi = ((phi_hi as u128) << 1) + ((phi_lo >> 63) as u128);
        let (zl, zc) = c_low.overflowing_add(phi2_lo);
        (c_mid + phi2_hi + (zc as u128), zl)
    } else {
        let (zl, zc) = c_low.overflowing_add(phi_lo);
        (c_mid + (phi_hi as u128) + (zc as u128), zl)
    };
    let (zi_fl, z_int) = unpack192(z_mid, z_low, mr, shift_in_sum_mid, frac_mask);
    let zi = if include_bounds || !z_int { zi_fl } else { zi_fl - 1 };

    let sx = (xi + 99) / 100;
    let sz = zi / 100;
    let m10 = (sz / 10) * 10;

    let sig = if m10 >= sx {
        m10
    } else {
        let (c_fl, c_int) = unpack192(c_mid, c_low, mc, shift_in_sum_mid, frac_mask);
        let q = c_fl / 100;
        let rem = c_fl - q * 100;
        let mut cand = if rem > 50 || (rem == 50 && (!c_int || (q & 1) == 1)) {
            q + 1
        } else {
            q
        };
        if cand < sx {
            cand = sx;
        } else if cand > sz {
            cand = sz;
        }
        cand
    };

    remove_trailing_zeros_u64(sig, 2 - k)
}

/// Compute shortest round-trip `(significand, exp10)` for finite nonzero `f32`
/// using the single-multiply reformulation (0 multiplies in shorter case).
#[inline]
pub fn dragonbox_f32_parts(v: f32) -> (u32, i32) {
    let bits = v.to_bits();
    let exp_bits = ((bits >> 23) & 0xff) as i32;
    let frac = (bits & ((1u32 << 23) - 1)) as u64;
    debug_assert!(exp_bits != 0xff && (exp_bits != 0 || frac != 0));

    let (fc, e2) = if exp_bits != 0 {
        ((1u64 << 23) | frac, exp_bits - 150)
    } else {
        (frac, -149)
    };

    let shorter = frac == 0 && exp_bits > 1;
    let include_bounds = (fc & 1) == 0;

    let (k, e_base, ml, mc, mr) = if shorter {
        (
            1 - floor_log10_pow2_minus_log10_4_over_3(e2),
            e2 - 2,
            4 * fc - 1,
            4 * fc,
            4 * fc + 2,
        )
    } else {
        (
            1 - floor_log10_pow2(e2),
            e2 - 1,
            2 * fc - 1,
            2 * fc,
            2 * fc + 1,
        )
    };

    let sk = floor_log2_pow10(k);
    let rshift = (63 - sk - e_base) as u32;
    debug_assert!(k >= PHI32_MIN_K && k <= PHI32_MAX_K);
    let phi = PHI32[(k - PHI32_MIN_K) as usize] as u128;
    let frac_mask = (1u128 << rshift) - 1;

    let c_prod = if shorter { phi << 25 } else { (mc as u128) * phi };
    let x_prod = c_prod - phi;
    let z_prod = if shorter { c_prod + (phi << 1) } else { c_prod + phi };

    let unpack = |prod: u128, m: u64| -> (u64, bool) {
        let ip = (prod >> rshift) as u64;
        let rem = prod & frac_mask;
        let is_int = if (0..=27).contains(&k) {
            rem == 0
        } else if (-11..0).contains(&k) {
            rem < (m as u128)
        } else {
            false
        };
        (ip, is_int)
    };

    let (xi_fl, x_int) = unpack(x_prod, ml);
    let xi = if include_bounds && x_int { xi_fl } else { xi_fl + 1 };

    let (zi_fl, z_int) = unpack(z_prod, mr);
    let zi = if include_bounds || !z_int { zi_fl } else { zi_fl - 1 };

    let sx = (xi + 9) / 10;
    let sz = zi / 10;
    let m10 = (sz / 10) * 10;

    let sig = if m10 >= sx {
        m10
    } else {
        let (c_fl, c_int) = unpack(c_prod, mc);
        let q = c_fl / 10;
        let rem = c_fl - q * 10;
        let mut cand = if rem > 5 || (rem == 5 && (!c_int || (q & 1) == 1)) {
            q + 1
        } else {
            q
        };
        if cand < sx {
            cand = sx;
        } else if cand > sz {
            cand = sz;
        }
        cand
    };

    let (clean_sig, clean_exp) = remove_trailing_zeros_u64(sig, 1 - k);
    (clean_sig as u32, clean_exp)
}

/// Pack 4 decimal digits (`0..9999`) into 4 little-endian ASCII bytes using
/// exact fixed-point reciprocal multiplies (zero divisions, zero LUT loads).
#[inline(always)]
fn pack_four_digits_le32(r: u32) -> u32 {
    let hi = (r * 5243) >> 19;
    let lo = r - hi * 100;
    let d0 = (hi * 205) >> 11;
    let d1 = hi - d0 * 10;
    let d2 = (lo * 205) >> 11;
    let d3 = lo - d2 * 10;
    (d0 | (d1 << 8) | (d2 << 16) | (d3 << 24)) + 0x3030_3030
}

/// Pack 8 decimal digits (`0..99_999_999`) into 8 little-endian ASCII bytes.
#[inline(always)]
fn pack_eight_digits_le64(r: u32) -> u64 {
    let hi = (((r as u64) * 109_951_163) >> 40) as u32;
    let lo = r - hi * 10_000;
    (pack_four_digits_le32(hi) as u64) | ((pack_four_digits_le32(lo) as u64) << 32)
}

/// Format an `f64` into shortest round-trip scientific notation matching Rust `{v:e}`
/// (`NaN`, `inf`, `-inf`, `0e0`, `-0e0`, `[-]d[.ddd]e[-]d+`), returning byte length.
#[inline]
pub fn format_f64_scientific(v: f64, out: &mut [u8; 32]) -> usize {
    let bits = v.to_bits();
    let neg = (bits >> 63) != 0;
    let exp_bits = (bits >> 52) & 0x7ff;
    let frac = bits & ((1u64 << 52) - 1);

    if exp_bits == 0x7ff {
        if frac != 0 {
            out[..3].copy_from_slice(b"NaN");
            return 3;
        }
        return if neg {
            out[..4].copy_from_slice(b"-inf");
            4
        } else {
            out[..3].copy_from_slice(b"inf");
            3
        };
    }

    if exp_bits == 0 && frac == 0 {
        return if neg {
            out[..4].copy_from_slice(b"-0e0");
            4
        } else {
            out[..3].copy_from_slice(b"0e0");
            3
        };
    }

    let (sig, exp10) = dragonbox_f64_parts(v);

    // Format `sig` (1..=17 digits) backwards into `digs[..20]` using 8-digit SWAR blocks.
    let mut digs = [0u8; 20];
    let mut dpos = 20usize;
    let mut rem = sig;
    while rem >= 100_000_000 {
        let q = rem / 100_000_000;
        let r = (rem - q * 100_000_000) as u32;
        rem = q;
        dpos -= 8;
        digs[dpos..dpos + 8].copy_from_slice(&pack_eight_digits_le64(r).to_le_bytes());
    }
    let mut rem32 = rem as u32;
    if rem32 >= 10_000 {
        let q = (((rem32 as u64) * 109_951_163) >> 40) as u32;
        let r = rem32 - q * 10_000;
        rem32 = q;
        dpos -= 4;
        digs[dpos..dpos + 4].copy_from_slice(&pack_four_digits_le32(r).to_le_bytes());
    }
    if rem32 >= 100 {
        let q = (rem32 * 5243) >> 19;
        let r = ((rem32 - q * 100) as usize) * 2;
        rem32 = q;
        dpos -= 2;
        digs[dpos] = DEC_PAIR_LUT[r];
        digs[dpos + 1] = DEC_PAIR_LUT[r + 1];
    }
    if rem32 >= 10 {
        let r = (rem32 as usize) * 2;
        dpos -= 2;
        digs[dpos] = DEC_PAIR_LUT[r];
        digs[dpos + 1] = DEC_PAIR_LUT[r + 1];
    } else {
        dpos -= 1;
        digs[dpos] = b'0' + (rem32 as u8);
    }

    let ndigits = 20 - dpos;
    let sci_exp = exp10 + (ndigits as i32) - 1;

    let mut pos = 0usize;
    if neg {
        out[pos] = b'-';
        pos += 1;
    }
    out[pos] = digs[dpos];
    pos += 1;
    if ndigits > 1 {
        out[pos] = b'.';
        pos += 1;
        let frac_len = ndigits - 1;
        out[pos..pos + frac_len].copy_from_slice(&digs[dpos + 1..20]);
        pos += frac_len;
    }
    out[pos] = b'e';
    pos += 1;

    let abs_exp = if sci_exp < 0 {
        out[pos] = b'-';
        pos += 1;
        (-sci_exp) as usize
    } else {
        sci_exp as usize
    };

    if abs_exp >= 100 {
        let h = abs_exp / 100;
        let r = (abs_exp - h * 100) * 2;
        out[pos] = b'0' + (h as u8);
        out[pos + 1] = DEC_PAIR_LUT[r];
        out[pos + 2] = DEC_PAIR_LUT[r + 1];
        pos += 3;
    } else if abs_exp >= 10 {
        let r = abs_exp * 2;
        out[pos] = DEC_PAIR_LUT[r];
        out[pos + 1] = DEC_PAIR_LUT[r + 1];
        pos += 2;
    } else {
        out[pos] = b'0' + (abs_exp as u8);
        pos += 1;
    }
    pos
}
