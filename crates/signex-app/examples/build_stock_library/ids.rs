//! Checked-in identity table for the stock footprints.
//!
//! Designs reference library primitives by `PrimitiveRef { library_id,
//! uuid }`, so these ids are a published contract: never regenerate or
//! edit them. They are the ids the first shipped `.snxfpt` files
//! carried; the generator reads them instead of minting fresh ones.
//! Adding a footprint means appending a row with freshly minted ids.

use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::PlaneId;
use uuid::Uuid;

/// Which builder authors a stock footprint. Keys each [`StockIds`]
/// row to its builder, so a new row cannot name a builder that does
/// not exist.
#[derive(Clone, Copy)]
pub enum StockKind {
    Soic8,
    Qfn16,
    /// Generic symmetric 0805 two-pad chip land.
    Chip0805,
    /// The same land with a cathode mark; pad 1 is the cathode.
    Chip0805Polarised,
    /// The other chip sizes, IPC-7351 Density Level B (manufacturer tables), plain then polarised; see `chip`.
    Chip0201,
    Chip0402,
    Chip0603,
    Chip1206,
    Chip1210,
    Chip2512,
    Chip0201Polarised,
    Chip0402Polarised,
    Chip0603Polarised,
    Chip1206Polarised,
    Chip1210Polarised,
    Chip2512Polarised,
    MountingHole3p2,
    Fiducial1mm,
    /// Three-lead SOT-23 (TO-236): pins 1 and 2 on one side, 3 opposite.
    Sot23,
    /// Narrow-body SOIC, 14 and 16 leads, from the makers' data sheets; see `soic`.
    Soic14,
    Soic16,
    /// 2.54 mm through-hole headers, single row 1xN and dual row 2xN; see `header`.
    Header1x02,
    Header1x03,
    Header1x04,
    Header1x05,
    Header1x06,
    Header1x07,
    Header1x08,
    Header1x09,
    Header1x10,
    Header2x05,
    Header2x10,
    /// 5.08 mm PCB screw terminals, 2 and 3 ways; see `screw`.
    Screw1x02,
    Screw1x03,
    /// HC-49/US SMD crystal, two pads; see `crystal`.
    CrystalHc49Smd,
    /// 3.2 x 2.5 mm ceramic crystal, four pads (terminals 1 and 3); see `crystal`.
    Crystal3225,
}

/// Identity of the stock library itself. Designs reference stock
/// primitives by `PrimitiveRef { library_id, uuid }`, so like the rows
/// below this is a published contract: never regenerate or edit it.
pub const STOCK_LIBRARY_ID: &str = "019df45d-af5e-7a00-8c3b-dd3bf89b40ae";

/// Pinned identity of one stock `.snxfpt` file.
pub struct StockIds {
    pub kind: StockKind,
    file_uuid: &'static str,
    footprint_uuid: &'static str,
    plane: &'static str,
    /// One id per sketch entity, in the order the builder pushes them.
    entities: &'static [&'static str],
}

fn parse(id: &str) -> Uuid {
    Uuid::parse_str(id).expect("stock id table holds well-formed UUIDs")
}

impl StockIds {
    /// On-disk name: `LocalGitAdapter` finds a footprint at
    /// `footprints/<footprint uuid>.snxfpt`, so the library lists and
    /// loads it only under that name.
    pub fn file_name(&self) -> String {
        format!("{}.snxfpt", self.footprint_uuid)
    }

    pub fn file_uuid(&self) -> Uuid {
        parse(self.file_uuid)
    }

    pub fn footprint_uuid(&self) -> Uuid {
        parse(self.footprint_uuid)
    }

    pub fn plane_id(&self) -> PlaneId {
        PlaneId(parse(self.plane))
    }

    pub fn entity_ids(&self) -> impl Iterator<Item = SketchEntityId> + '_ {
        self.entities.iter().map(|id| SketchEntityId(parse(id)))
    }

    /// Every id in the row, for the table-vs-committed-file check.
    #[allow(
        dead_code,
        reason = "used by the determinism test, not the generator binary"
    )]
    pub fn all_ids(&self) -> Vec<Uuid> {
        let mut ids = vec![self.file_uuid(), self.footprint_uuid(), parse(self.plane)];
        ids.extend(self.entities.iter().map(|id| parse(id)));
        ids
    }
}

pub const STOCK_IDS: &[StockIds] = &[
    StockIds {
        kind: StockKind::Soic8,
        file_uuid: "019df45d-af5f-7bb0-914a-26cc90477b10",
        footprint_uuid: "019df45d-af5f-7bb0-914a-26b538180e51",
        plane: "e09fba70-a152-4bdf-a5b9-63e910b7feb9",
        entities: &[
            "a8e5614e-fd34-4ed7-843f-4e14aa2ad385",
            "361ff8ec-6f30-4611-a6ae-23539330f3f6",
            "ab4568ce-13da-4245-9e41-f5bd0db95882",
            "53b621c3-5e5e-4776-935c-4b429da345ad",
            "ec21901f-1dec-4e86-9d8e-7f560512dde4",
            "f8cb1015-8afe-4520-b623-26a290925a83",
            "cd2740e0-0b32-4aa6-a641-87f428137e6e",
            "2af18275-f777-40c2-90ac-e382bb4da9d2",
        ],
    },
    StockIds {
        kind: StockKind::Qfn16,
        file_uuid: "019df45d-af61-7612-8d18-c80e4c879451",
        footprint_uuid: "019df45d-af61-7612-8d18-c7f4c67e4b0e",
        plane: "820e5c14-38a5-480a-9098-08579b42ef2d",
        entities: &[
            "f83b5630-3d88-4bdd-b8f9-46f0a8565577",
            "1707c465-dcd3-4895-9926-70267973ba1c",
            "56b4c552-855b-4b61-8975-6f44107d97e5",
            "7a701422-da8f-4f1a-9915-de54ca7ea5db",
            "40918ad0-1223-4928-8d7d-7460fed0173a",
            "61e00863-ed6f-406d-9e62-f0b752e0203a",
            "53fb08b5-a61b-4bdb-a4d6-b567d5cf1909",
            "43661ebe-cad5-4976-aa03-80034b7cbe4c",
            "b842a0e5-c7b0-411a-bd83-d9ead411b85b",
            "d73e721d-e653-400c-baa5-4cb59d422bdc",
            "6b691a25-b7df-4e85-b9d0-202cba270eb0",
            "22ca65aa-011d-4db4-b215-19ec429ce816",
            "b2b8e853-45b5-4260-9acc-94f19e238c44",
            "97191339-fd95-4500-8021-72c38ac4c4f9",
            "434e5442-6831-4d41-9209-dac04c1069b1",
            "eab4a114-124e-44cb-b1c8-a3bfde628ca1",
        ],
    },
    StockIds {
        kind: StockKind::Chip0805,
        file_uuid: "019df45d-af64-7bb2-b787-add74d246d40",
        footprint_uuid: "019df45d-af63-7823-b5c3-01594028ccef",
        plane: "cdbf6963-91f5-44b7-9f96-a2e01a046265",
        entities: &[
            "7c39d334-33d5-41a9-be67-8df6b3b0f382",
            "321de7ce-bd80-4bef-9fc4-a2a8fe6bc82c",
        ],
    },
    StockIds {
        kind: StockKind::Chip0805Polarised,
        file_uuid: "019df45d-af67-7c20-9d3e-5a1b6e0c4f11",
        footprint_uuid: "019df45d-af67-7c20-9d3e-8b2f1d7a3c05",
        plane: "8a342c96-d25f-4908-b59a-7f6af7468ca1",
        entities: &[
            "b708e751-f11f-4bbc-8100-c75df9fdec73",
            "d454d0c0-8993-44dc-bbc6-ddee08f74868",
            "c28fd9f3-638f-4440-9ed8-190c58a6f17e",
            "58ea49eb-0a16-407d-b677-1a20322ad110",
            "7fff648f-930d-4e7e-a1e8-ddcc9023e196",
        ],
    },
    StockIds {
        kind: StockKind::Chip0201,
        file_uuid: "01a19e33-2796-74bf-abe5-fe785f7fc80a",
        footprint_uuid: "01a19e33-2796-7da8-baed-c4c3724be106",
        plane: "a833dda6-499a-4cbf-939a-bd72a859c5e0",
        entities: &[
            "e30941c4-5e1f-4649-8a8b-91f86c019117",
            "84b977da-682f-41a0-a0a1-06f10b7f3138",
        ],
    },
    StockIds {
        kind: StockKind::Chip0402,
        file_uuid: "01a19e33-2797-75c9-b10b-f10dd41c31a5",
        footprint_uuid: "01a19e33-2797-745c-9675-54d6083ca3c0",
        plane: "bc0d6e23-2bbc-4dfb-97d9-2900379cfb8c",
        entities: &[
            "be677e0d-f7d9-4ad0-bbd1-7b7ba69b98ee",
            "5ddaf2b8-e805-4b47-ab32-0123cd159ed9",
        ],
    },
    StockIds {
        kind: StockKind::Chip0603,
        file_uuid: "01a19e33-2798-7dab-9895-3fa02e2c366d",
        footprint_uuid: "01a19e33-2798-728e-8be0-44de7d2aebed",
        plane: "03404470-7339-4778-b0ab-46299ae7154b",
        entities: &[
            "97241bd9-24ef-412f-afdd-fd4a5942f055",
            "3b8c5c18-c887-4e5a-99e1-405c47d913e8",
        ],
    },
    StockIds {
        kind: StockKind::Chip1206,
        file_uuid: "01a19e33-2799-7161-9341-e36bb2bf77d6",
        footprint_uuid: "01a19e33-2799-7943-b61c-4a0297f0155d",
        plane: "2a60d2e8-c51b-4fa9-b61a-1cc5eabfaa4c",
        entities: &[
            "8edf6d6e-a01c-45fc-bbce-6ccf8bb45973",
            "b788abc2-fa1b-42ea-b876-767ffa4e5dd9",
        ],
    },
    StockIds {
        kind: StockKind::Chip1210,
        file_uuid: "01a19e33-279a-7e0e-bea2-2b118af8d0e0",
        footprint_uuid: "01a19e33-279a-7520-8444-679b090e7b0e",
        plane: "dfda13b6-64dc-4c86-8291-8dc23af6f1a7",
        entities: &[
            "c2a44ca5-5fac-48e5-8a05-2377fd50da8f",
            "6d2a59ee-b0d8-45b0-bdf1-1e11bf490e97",
        ],
    },
    StockIds {
        kind: StockKind::Chip2512,
        file_uuid: "01a19e33-279b-7e29-afd6-d47a9e279e66",
        footprint_uuid: "01a19e33-279b-774f-a1d0-e5ad64238119",
        plane: "6b20128f-05eb-44b8-bd27-e86683473972",
        entities: &[
            "0e71df6f-d4cd-44c0-835e-6881de15cab4",
            "cda853a4-3665-4ffd-9f56-f1d4c28076e0",
        ],
    },
    StockIds {
        kind: StockKind::Chip0201Polarised,
        file_uuid: "01a19e33-279c-7c97-8510-0c7ce339402b",
        footprint_uuid: "01a19e33-279c-7d8b-82d2-948cae6fd72c",
        plane: "54da35ee-d9c3-4b5c-9e44-3f0986d67f35",
        entities: &[
            "8a3f6e82-1107-4720-852c-73d95061aa9f",
            "ad470e63-e8b2-4f2d-8e9c-a594ffd6a026",
            "ed758f45-b9ac-4b73-abb5-4c2281e51076",
            "99d787fc-f213-4354-8f5d-021abc4f5f9b",
            "c5819f67-5479-4152-8c1b-c6372053f7f8",
        ],
    },
    StockIds {
        kind: StockKind::Chip0402Polarised,
        file_uuid: "01a19e33-279d-732e-80f7-070a8edf5dc9",
        footprint_uuid: "01a19e33-279d-7096-920f-4ddc00d6d8da",
        plane: "aef479f2-3b07-446a-af52-d9c9847ea0e8",
        entities: &[
            "e37d8410-d595-4e88-a0cd-149027ed62f7",
            "143e650f-329e-4f96-9251-c4adc3d401d8",
            "63e72586-fd60-4ba0-9893-bbc19d016826",
            "a4f822f2-00bb-4b5d-945b-2ec82cd9b517",
            "52b6e0e0-1b9a-4670-8490-2202f6976209",
        ],
    },
    StockIds {
        kind: StockKind::Chip0603Polarised,
        file_uuid: "01a19e33-279e-714b-b048-d3c5e94a3dfa",
        footprint_uuid: "01a19e33-279e-7342-98bb-a399d29a6f05",
        plane: "02543940-60e4-4691-adbf-80c3513d28dd",
        entities: &[
            "e73a0f12-8e63-4d6c-9e90-3c4e5cdc7a32",
            "06b7f3bb-1d76-4988-98e3-ff2b6e99df56",
            "35a084cb-a867-4e53-8215-1e03e99e140c",
            "f0ead269-723a-4ae1-97b8-24ab103f8c13",
            "bcc8b02b-bd8c-485c-b93d-12c130e997ad",
        ],
    },
    StockIds {
        kind: StockKind::Chip1206Polarised,
        file_uuid: "01a19e33-279f-7607-8aeb-6a00c22de9ca",
        footprint_uuid: "01a19e33-279f-7357-a84f-b0975a165008",
        plane: "be3169f8-3221-42e9-892d-e6b73c5a8a1d",
        entities: &[
            "b33182ff-c9bd-43b1-a495-d5c67e766ff8",
            "e66108fc-40ef-488a-bb2b-2dcad0d2906b",
            "d010410d-c168-45bb-981a-ba70eb7fe873",
            "1e9af685-2c1f-4a66-bfbb-b6d706afe5b6",
            "c38324b6-9477-4bfd-afc3-a22c45a1f00f",
        ],
    },
    StockIds {
        kind: StockKind::Chip1210Polarised,
        file_uuid: "01a19e33-27a0-7708-a9c8-f2f94b56205f",
        footprint_uuid: "01a19e33-27a0-7771-b34f-1d31e6970134",
        plane: "aacb68d6-d9d7-4398-8c49-4f81b60ba474",
        entities: &[
            "1bcd4d36-06a5-429d-a3dc-972608961b01",
            "a6503928-5ac0-4a11-9e48-9b97a5a9e7b9",
            "bc7cd778-fd98-4e34-9e48-829e7efd10bb",
            "ee10a4e8-17be-487f-b1d9-e750498a8421",
            "f082ed9a-dac5-4592-a395-9289e66edeef",
        ],
    },
    StockIds {
        kind: StockKind::Chip2512Polarised,
        file_uuid: "01a19e33-27a1-700b-b310-48232a08c82f",
        footprint_uuid: "01a19e33-27a1-74e9-87bd-333cfbb61d03",
        plane: "d4f7b99d-557a-4d74-8cc0-75445341a856",
        entities: &[
            "90aa3c83-521b-428d-b5ae-e3ea1e73bf64",
            "e33300bd-35e1-445f-a0c7-3103e47aa2fc",
            "03bbd0cc-5b97-4cb8-94f7-fe0af079ed99",
            "5932cf4b-af7a-48c4-b5b1-764e14d662f4",
            "aa6684f6-ecd8-4d75-b623-6eb72b305eeb",
        ],
    },
    StockIds {
        kind: StockKind::MountingHole3p2,
        file_uuid: "019df45d-af65-71a1-b568-29e703608649",
        footprint_uuid: "019df45d-af65-71a1-b568-29d0a5242184",
        plane: "6287d9cd-d2d8-4190-bd2e-46de49a389ac",
        entities: &["a2de0bf0-adc5-448c-adf8-3b190a702392"],
    },
    StockIds {
        kind: StockKind::Fiducial1mm,
        file_uuid: "019df45d-af66-75c0-b9cf-2bbf173b0066",
        footprint_uuid: "019df45d-af66-75c0-b9cf-2ba7e253d69c",
        plane: "7c74fab9-10b4-4550-aad0-cec6d5b2c3e9",
        entities: &["4373d9fb-b5a8-49e6-adc7-5f6307803a36"],
    },
    StockIds {
        kind: StockKind::Sot23,
        file_uuid: "6fb3666c-71f4-4c78-bf12-6535674eb12d",
        footprint_uuid: "1fee7be8-629b-447a-a98e-746df8bed8af",
        plane: "9b7fa1e5-063f-4555-9d00-efa5f2f8b171",
        entities: &[
            "a962386a-5ef1-4a3c-b047-d342b0bd6a76",
            "392771c9-7439-4707-885f-513ff01da7fa",
            "7805c96b-4387-435b-9ccb-39736ee85fea",
        ],
    },
    // The datasheet-derived lands (#3285, #2479). The SOIC-14/16 and header
    // ids were minted while those lands were held and keep their values.
    StockIds {
        kind: StockKind::Soic14,
        file_uuid: "01a229f1-2825-76ad-a3f6-e7d3caba5eaa",
        footprint_uuid: "01a229f1-2825-792c-b883-2caf7a907f74",
        plane: "a6b35824-68ac-4347-9bd7-a186646d7c18",
        entities: &[
            "d3cdcb06-6d10-473b-8703-f173fa819d3a",
            "d0e92125-ebf8-40f6-9ad1-63f59e4ccc81",
            "0b12dcef-6946-4ecb-9319-777be00569a6",
            "a62a6bf3-bb2d-4a5b-bc55-4b2c3aa3e61f",
            "67f9f8b5-a9e6-4a61-b9ca-9b15df48a0a6",
            "0db63628-0bb3-44e4-9689-1fc516c43426",
            "5a8cc13b-7c14-4b8d-bd2f-6cc6a6a96027",
            "cc264972-21af-4143-ab1f-8c3662db1885",
            "2fbbb8c9-a28e-4b84-9532-aabd9963df99",
            "5ae7f165-e66b-4976-89bd-928aa3806c45",
            "a762fc76-3a7a-4ee6-8c33-2e841e901074",
            "a1121109-2605-4d4a-8915-f8817602a81d",
            "d459ff7c-26a3-44ea-927e-3a766033603a",
            "ac159605-3987-47f8-84aa-3c78d8a471da",
        ],
    },
    StockIds {
        kind: StockKind::Soic16,
        file_uuid: "01a229f1-284a-79e7-bb44-2bc4b8ddcdc9",
        footprint_uuid: "01a229f1-284a-746a-8515-37e0c5836200",
        plane: "1bc084e5-8b71-4844-8b81-81852e4899d2",
        entities: &[
            "5bc29f6f-9027-424c-a298-7ecd4fa59144",
            "bcb65cd2-573f-49cf-a364-c262e3a1aeac",
            "4f9010ef-9689-4e12-950a-d937065c9da6",
            "09a4259c-141c-47d6-bad6-170419f40561",
            "65bd06bc-edbb-4e83-9010-3bc207c7f907",
            "0e2ea384-8108-4dbe-84e3-e351e1f3a768",
            "3937ae0b-a1a9-44f9-9de7-6173858a80b7",
            "8e1a9792-2fac-4103-9ebd-dccaa051d64d",
            "9243bfcd-993a-4d9a-9358-8129e19b488d",
            "e45a9117-d775-449f-aac5-bb6f05921c12",
            "b1cc82c0-67fa-482a-904a-868b19fac6c7",
            "6064f47a-cf6b-4322-9d19-6539547e6369",
            "fa4e76e4-3fdd-47ca-ba2d-b6ac7caaa3bb",
            "87afe2d4-cd2e-4b68-95c5-04caf8477eef",
            "f7eae304-1ec9-4613-a440-f50d70d0ba5d",
            "6337c077-3d05-44a6-8675-70dc2f62852e",
        ],
    },
    StockIds {
        kind: StockKind::Header1x02,
        file_uuid: "01a229f1-286f-732f-bb4a-ee06aec11afc",
        footprint_uuid: "01a229f1-286f-763d-91e3-931ac2189254",
        plane: "d834958f-9884-4111-bf51-afe02cef210a",
        entities: &[
            "35dadc9d-5c3a-4a4e-b694-a8fa953685d6",
            "60af639a-b724-42dc-9a03-deeffd410304",
        ],
    },
    StockIds {
        kind: StockKind::Header1x03,
        file_uuid: "01a229f1-2894-70d6-938c-45dd055f5455",
        footprint_uuid: "01a229f1-2894-7028-95e6-0f89c90d5edc",
        plane: "d9ee87d7-6ed4-4aef-8f75-b988e85ea4b5",
        entities: &[
            "031bb48f-bbc4-48bb-8ade-fda376acfc7b",
            "0c1cf358-7fb9-4981-a520-329c6afea12b",
            "25926ebd-5941-4cd5-9e81-f5f1b4b6f6f8",
        ],
    },
    StockIds {
        kind: StockKind::Header1x04,
        file_uuid: "01a229f1-28b9-79dc-908f-d8d0df272683",
        footprint_uuid: "01a229f1-28b9-71ad-88fd-f6c60c0d96ca",
        plane: "d96c9e12-4722-4d29-85ca-1acfc962ebee",
        entities: &[
            "d74eb6f3-3c19-4a31-8472-e43222e87531",
            "e50e0b02-a025-4202-b490-9fc6d324bc26",
            "13e51452-625c-4998-be48-dfda9c0f7dcc",
            "31ff101a-2eb8-4554-b1b8-04d0a394e511",
        ],
    },
    StockIds {
        kind: StockKind::Header1x05,
        file_uuid: "01a229f1-28de-7b44-9134-3735d6b0130f",
        footprint_uuid: "01a229f1-28de-78b8-998e-6f9b2e64e60a",
        plane: "0cf673d3-1f7a-4808-8a04-800384c801cb",
        entities: &[
            "6090b3c4-5d4e-4b31-a13c-49e2e97aaa65",
            "fb065310-ae4a-48d8-9261-951646bb5151",
            "4b125a5a-081e-4dd2-99ba-44b937f8df7c",
            "08c52980-1d25-4c89-872b-8d1f52f108e1",
            "ba4c5e6d-04a7-4626-99bd-5879b9dd7a4b",
        ],
    },
    StockIds {
        kind: StockKind::Header1x06,
        file_uuid: "01a229f1-2903-7370-ab57-4474d875ea1c",
        footprint_uuid: "01a229f1-2903-7cf6-a3f6-35353e5d5731",
        plane: "62485fe0-60bd-4cba-bff8-42da3e264c4c",
        entities: &[
            "6e3f6501-9ea4-459c-89f2-f18c4c53e865",
            "d3254d4e-bd49-4d48-a14d-d744f56dceef",
            "723950b6-6021-44cc-afe3-de6618f957fe",
            "b3288bb3-e138-4ff5-a598-fb28fe6cab7f",
            "7660ebb1-d6ff-4b5c-aae9-714a80806365",
            "0ef59725-31f6-4ad5-b387-69321e1a0667",
        ],
    },
    StockIds {
        kind: StockKind::Header1x07,
        file_uuid: "01a229f1-2928-7812-9658-abe938d57258",
        footprint_uuid: "01a229f1-2928-7698-9c8e-ed73dc3d9dee",
        plane: "f0b5f9ae-9a43-4893-9d89-f7cd389de9e9",
        entities: &[
            "d4cd5a3b-49a8-4c2e-abc8-b3d5fe1315af",
            "9c55daaa-1f15-4a85-a60a-fe506d088ec2",
            "59acabc6-964b-4a6f-ad98-9057f4cdb616",
            "63385449-3b0a-4d40-a42b-9ce0a65139a4",
            "c9a1f4b1-473b-4f25-bf0b-339039ac2566",
            "7988f0e6-a8aa-4c1e-aaa4-8009c48f5ec7",
            "995c369c-da7e-47e9-8978-48af20126d14",
        ],
    },
    StockIds {
        kind: StockKind::Header1x08,
        file_uuid: "01a229f1-294d-74d3-82fb-c3e21d0b3c8a",
        footprint_uuid: "01a229f1-294d-7546-9b2f-50939cfb2bd3",
        plane: "db95cae9-dd81-47e7-b3db-1b5e055777f4",
        entities: &[
            "b6b5b02c-2410-4f08-9c11-4b916ab0ecc9",
            "899b50cc-dbec-4602-8c12-02c57b64519c",
            "cc5dee73-bef7-4169-83b4-d0b606b9a9f4",
            "6c7ef7a5-5014-44a4-933d-91dbb69e9400",
            "37241c5c-a23c-4368-ab53-e03f7dc6e5c0",
            "385b4c7c-a196-4114-9c16-db4f402491ae",
            "6bd42fc6-e1fb-4753-b4b2-7edff1fddf1d",
            "2ae127e8-b408-40df-b981-24600200cc95",
        ],
    },
    StockIds {
        kind: StockKind::Header1x09,
        file_uuid: "01a229f1-2972-76a5-8a16-7b28e9ce3c69",
        footprint_uuid: "01a229f1-2972-7658-9256-ccc0b0b997df",
        plane: "96386507-9ebf-417e-bf9c-18be57e55c48",
        entities: &[
            "ba80cfcf-6794-4266-a0db-f0e4d589d78d",
            "8c323c29-35b6-4f11-be9e-62b7b6d48d6c",
            "38301671-941a-470c-8bb1-81c4f3a94fe9",
            "aeca6094-cbb1-45bf-bd21-01f2c16a2022",
            "9747319f-a042-4092-ac11-b54cf6654b15",
            "156b50c6-d835-488f-8095-03d5615cf541",
            "d3c7f4b3-205c-4ee9-980b-782a7101078e",
            "159897e9-0258-4cab-bc8d-7d9cd4200096",
            "075a94ea-cbf9-4d3b-ae1f-e438d51b8ca5",
        ],
    },
    StockIds {
        kind: StockKind::Header1x10,
        file_uuid: "01a229f1-2997-7eff-8a66-c0bfce09f7ab",
        footprint_uuid: "01a229f1-2997-7f0f-bf32-ed2eeb645c39",
        plane: "7a5b3de7-152c-4e64-bf20-7ccc960581b8",
        entities: &[
            "02a86c7c-9a1b-4f29-917d-ff7806f76926",
            "14e3685b-0142-4449-a229-2e6aeab1bd19",
            "c796114d-3002-4de7-b878-2d2e5a0bd492",
            "47644afb-ba1b-452f-b80d-036207f8320f",
            "c75b2913-4ca6-424e-a0e1-55f980f33123",
            "a867e1c5-ab33-4626-b86d-60f5574ff30e",
            "aedf6e7d-08f4-4505-bd5a-498d24f4b382",
            "ed2812cf-c6e0-4834-8514-5528db3c9a56",
            "de5bd4c7-e8ba-45d9-858b-08e8dc2e3a0e",
            "68bff5f1-b8ff-48ba-a71c-538ca851b926",
        ],
    },
    StockIds {
        kind: StockKind::Header2x05,
        file_uuid: "01a229f1-29bc-7c5b-a993-c892a252b0cf",
        footprint_uuid: "01a229f1-29bc-724d-be0c-cdc315de25b6",
        plane: "22d108ee-f0f1-4cc5-bbf5-6b2f523768ab",
        entities: &[
            "6557287a-b50a-4856-8a38-b2a23a2c7a23",
            "e2d892c0-ca8f-4eda-9dc2-9071aefcddfe",
            "b4bb480d-77d1-4d55-aef9-b0eca8527761",
            "a224c410-c8c4-4768-a001-b83353932b2a",
            "e8396d2e-d0bf-4329-bd34-2627a8b0757e",
            "7db7c1ac-e835-4d88-9a58-8479475782f9",
            "a380d688-4452-487c-bede-bf0526a1af46",
            "e5e2380c-0655-4240-a1c8-979a7c8dd50e",
            "9f619bbb-6a73-44bd-ac57-1238fcf89b2d",
            "d5b3510e-61c5-47ea-991f-2a991d608847",
        ],
    },
    StockIds {
        kind: StockKind::Header2x10,
        file_uuid: "01a229f1-29e1-776e-8415-5c451f3f692a",
        footprint_uuid: "01a229f1-29e1-718d-b3fd-98f731149fe4",
        plane: "b6a8990c-ba80-47cb-a6de-4ff0d8c1ca7a",
        entities: &[
            "b8f8ec68-8d17-477b-910e-656b6da37b84",
            "0593460e-4e3d-4952-be01-83d3d6e15de8",
            "c6ef9f15-1d9b-4300-a0f9-4c8fa5848fa4",
            "07f45f24-57c4-476c-b5e4-683ba6d90073",
            "c6e39462-7a44-4611-896e-66c5f28eb7ea",
            "3a246758-6c6c-47d7-802f-cd852acc5f2e",
            "fa0a206d-2a5c-4c94-a4c0-ded7a34543dd",
            "2f8e5067-43a6-45d4-b7bc-bb93f583bd5c",
            "4163d510-2044-4998-b35e-87da857b8e96",
            "96ecf2c3-7da9-4dfd-9dd1-3c89aa04837a",
            "cfbef444-41dd-42f5-ab3e-4e72a0a59079",
            "be97cc56-9e3f-4c63-9bc2-e03dae55598f",
            "78ecaa46-a514-4779-8803-f16c596e83b8",
            "d1fb7819-8a31-4361-a834-a315845f29ce",
            "e2395fb9-0215-4b00-ba66-bdd9438ce2bb",
            "e1f3d5d5-1755-48d4-a38d-9ccf01ad2b4d",
            "60248166-429c-497a-bdf7-87c40df6933b",
            "71a0d432-20d8-4afa-9bb7-8f5dc72e6024",
            "c8649510-70be-4e9b-bdd3-ec39bebafa1e",
            "c9c697c4-c7d0-446a-ac30-fbec4096e20d",
        ],
    },
    StockIds {
        kind: StockKind::Screw1x02,
        file_uuid: "01a2378f-6405-799d-a6a3-418f71b1bdef",
        footprint_uuid: "01a2378f-6406-707a-98fd-3b0d8cbbb8e8",
        plane: "84bcc2ea-afc6-4f09-8644-a5215cdaeb92",
        entities: &[
            "ded0d7ca-1197-424b-88bb-e8d7f21e604b",
            "690bdd08-54a5-4ada-9b1c-cf666596f26c",
        ],
    },
    StockIds {
        kind: StockKind::Screw1x03,
        file_uuid: "01a2378f-6407-7b8f-ad73-fb03345f2536",
        footprint_uuid: "01a2378f-6408-775e-99d6-50076517ef0a",
        plane: "7959b0e4-1eab-478a-9911-f7a60c2c6ca9",
        entities: &[
            "fcaba7d7-ada4-4125-b986-4115411faa55",
            "f460e89d-f5c7-4492-8067-1057e9b1f7ef",
            "3c522833-77b7-440d-afb8-e7bd167f9003",
        ],
    },
    StockIds {
        kind: StockKind::CrystalHc49Smd,
        file_uuid: "01a2378f-6409-75bf-aaa6-f6a9c49c6a56",
        footprint_uuid: "01a2378f-640a-70ce-8e94-c1bc34109706",
        plane: "3f167ae7-2bb9-4c82-b09d-0353d47e7e7c",
        entities: &[
            "f61672a7-3e10-4f86-840d-4b8a277e2993",
            "db885ad1-45ba-462d-830d-17f73f0be744",
        ],
    },
    StockIds {
        kind: StockKind::Crystal3225,
        file_uuid: "01a2378f-640b-7e22-b658-d46c71ee1f7c",
        footprint_uuid: "01a2378f-640c-7608-9bcb-45f71550e420",
        plane: "dfa81bec-5e22-4d66-8a2f-da45861210a4",
        entities: &[
            "c89272e6-2553-4bbf-af23-f635b210d635",
            "6c357ec0-6ed4-4fae-8fb9-57fb7ca4be56",
            "c5e60e17-3bcd-42d4-9839-f9fa007258b3",
            "40e3a286-65fd-4d7b-9dca-ae82dd74bbd2",
        ],
    },
];

/// Pinned identity of one stock symbol: `(symbol name, file uuid,
/// symbol uuid)`. Each stock `.snxsym` holds a single symbol and is
/// written to `symbols/<name>.snxsym`. Like the footprint rows these
/// are a published contract: never regenerate or edit them, only
/// append rows with freshly minted ids.
pub const STOCK_SYMBOL_IDS: &[(&str, &str, &str)] = &[
    (
        "R",
        "57854c3b-c51b-403d-b488-5953c9567113",
        "bf88a609-74df-4453-a656-d68ef86e421d",
    ),
    (
        "C",
        "ca480ad0-f6a0-4798-a8e8-41d46082dbc0",
        "9b489446-5f4e-4f4f-a166-85c076b4ff18",
    ),
    (
        "C_Polarized",
        "253b6003-fa61-4cce-9cb0-6274b768ce2f",
        "2604013a-f69d-4802-827d-9e5add7d2356",
    ),
    (
        "L",
        "3a3a79ea-de2d-4995-9dd1-736030c60c4c",
        "53e23353-f544-4652-8123-b8666f5986b9",
    ),
    (
        "Ferrite",
        "e288a70a-095b-4259-944f-4f63a9f33a7d",
        "9b67ea2f-57cc-464f-b39b-80a1508c1ca9",
    ),
    (
        "Fuse",
        "6e84840e-a540-4cc1-a686-512202445150",
        "018d4323-4516-4c9d-8b60-fbc6662e7848",
    ),
    (
        "D",
        "cdca28d0-3cf7-4d61-b32b-d4f6a47db3f2",
        "1288921b-aa3c-46a2-8ef7-31d1f7ec5834",
    ),
    (
        "D_Schottky",
        "86ed58c6-db77-432b-85b1-09065d17e744",
        "3b71eb69-67e4-434a-9b74-ded23c704b68",
    ),
    (
        "D_Zener",
        "f1a4c0a6-bf5d-4636-8866-c8d88aeb9fad",
        "a23b688f-74d9-40b5-93c4-6d48114992bc",
    ),
    (
        "LED",
        "d50383cb-013d-4fc4-9874-6e6196548032",
        "c2368f96-f502-4125-94e5-029eaa698ede",
    ),
    (
        "Q_NPN",
        "8c48665d-b41e-433b-9edd-54b86ed4dfd4",
        "3aa4c65d-91dc-46f4-b1cd-bd010bce921d",
    ),
    (
        "Q_PNP",
        "5f2a25c6-f838-4446-8922-057c4109daa3",
        "0cbf07b0-c162-4567-9e9a-78c089e24d52",
    ),
    (
        "Q_NMOS",
        "246539ea-07cb-4232-a434-c64d22674dd9",
        "2a530743-7082-424f-bfad-ba7f0e1e858e",
    ),
    (
        "Q_PMOS",
        "11898e98-1cf7-4f6c-b0c7-c88853622bf7",
        "e7e9f067-7a54-43a3-bafb-87a4cfa17d79",
    ),
    (
        "Crystal",
        "d96f20fe-43e6-47e8-ba6f-f87041760138",
        "60f53907-9a68-4b5e-a5a2-24b258a0901a",
    ),
    (
        "GND",
        "1e63f24a-321a-4496-b4f9-3b32e1af6565",
        "95fe9d07-40cb-4756-903f-e722b9b3df63",
    ),
    (
        "VCC",
        "67ed41b2-79ca-401b-a8c4-d1ff9c6cffc2",
        "a320b61f-58ec-4ffb-b2f1-cf36c00ed9d6",
    ),
    (
        "+3V3",
        "e58c46cd-6870-4bfb-9278-eef1afa95d0b",
        "1908711d-a1cf-4cdd-9420-8bdf894680c1",
    ),
    (
        "+5V",
        "f1d0ec04-e9ea-40f4-ac6d-07848c8e7004",
        "e4ef583f-8d7b-4f10-a9c7-d879f9e11482",
    ),
    (
        "IC_Generic",
        "b606f296-15d0-4d79-8481-59c4edca9985",
        "15fc3bcf-6b70-413d-89a0-36e9d5ab5319",
    ),
    (
        "Conn_1x02",
        "c42a7c67-f9a0-4467-be0b-a67fa56bc2c6",
        "01a13ac9-cda8-487d-a53f-945732e945e0",
    ),
    (
        "Conn_1x03",
        "abca7e23-d806-4d39-95f4-d9a2f17ee48a",
        "d4f30085-41dc-458b-b7cc-0a3be9242226",
    ),
    (
        "Conn_1x04",
        "62131cb1-c0e0-43e0-8f12-4e5ac5e4a3b1",
        "a6bcc7d8-26ad-48ca-9347-7ddd4ff2326a",
    ),
    (
        "Conn_1x05",
        "a28dd740-b994-421c-9e77-c3b20da8df5e",
        "1048ab67-cd77-4cad-a969-6380151c78de",
    ),
    (
        "Conn_1x06",
        "15411de1-42d3-4ae8-b105-8ead8714b324",
        "a8dc8059-32fa-4317-922c-2664893d3451",
    ),
    (
        "Conn_1x08",
        "db1cb22c-05c9-492b-96de-14a362d971fe",
        "36e24ede-f621-49cb-8c6c-3016d54640b9",
    ),
    (
        "Conn_1x10",
        "c29d38e1-580f-4b5b-800d-90050306e7c6",
        "8d2e9e62-fc08-4777-bc43-dd5e0b68cf19",
    ),
    (
        "Conn_2x05",
        "c8916cf4-7898-403c-9555-c102d965ea86",
        "243191a8-f6cd-472f-8356-61f3df22e5eb",
    ),
    (
        "Conn_2x10",
        "01d68439-df1d-4464-857c-cb82439bd559",
        "d64fe024-5686-4d71-96c9-dcf1ce295ebd",
    ),
    (
        "Screw_1x02",
        "a3c3f38f-10dc-4990-acc1-e2d3e6b86176",
        "f3cab735-da24-44e6-bb3e-4615efc900f1",
    ),
    (
        "Screw_1x03",
        "fe5d8b88-5429-4c0a-945b-8b597d837c2f",
        "b5a279c3-0dcc-44e8-b2e4-6659eeb85bf0",
    ),
    (
        "74HC00",
        "e8769a2c-0221-4c74-b9e2-fab7fcc927d1",
        "89216e25-1574-48a2-b782-bf247ea267ac",
    ),
    (
        "74HC02",
        "91da6eb5-dfe4-446c-86df-2c9d834f1112",
        "e35c6a45-ff32-4c9d-8569-41ad556d3343",
    ),
    (
        "74HC04",
        "c4061779-8926-469c-9ccb-50e0bb59ebe9",
        "d22fdf64-507b-4437-b995-58404735a4aa",
    ),
    (
        "74HC08",
        "41cb3b0d-568b-4e77-bcaf-9b2c6b07d9b8",
        "85b91fa5-96c5-4d28-b3c5-6f672b72fc15",
    ),
    (
        "74HC32",
        "c68aead3-7ed8-41da-831e-2fd80ef1fb04",
        "8e2bf1d2-8728-4329-ac45-9db91ccf043f",
    ),
    (
        "74HC86",
        "01f2137c-4d2e-4b80-8756-358a0aba2f5d",
        "f5650d62-9751-4109-a389-5bcbdaeb099c",
    ),
    (
        "74HC14",
        "ada8ef93-8c05-4507-a5c7-475a6bfe4d8f",
        "208165e1-a261-489c-829f-d9d2c551f940",
    ),
];

/// Look up the pinned `(file uuid, symbol uuid)` of the symbol called
/// `name`. A builder without a row is a programming error.
pub fn symbol_ids(name: &str) -> (Uuid, Uuid) {
    let (_, file, symbol) = STOCK_SYMBOL_IDS
        .iter()
        .find(|(n, _, _)| *n == name)
        .unwrap_or_else(|| panic!("no pinned id row for stock symbol {name}"));
    (parse(file), parse(symbol))
}
