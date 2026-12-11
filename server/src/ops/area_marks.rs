//! An Area's mark, the small square beside its name: the first letter of the
//! name in a colour derived from the Area's ID, unless an Admin of the Area
//! chose an icon or a colour from Turtle's palettes (#230). Only names from
//! the palettes are stored, so a palette can change without touching what is
//! stored: a name it no longer has reads as no choice. An Export of a whole
//! Area carries the choice in `_area.json` at its top, and an import at the
//! top of an Area brings it back.

use super::areas::{self, Area};
use super::permissions::{self, Role};
use super::{Catalogue, Core, OpError, OpResult, Principal};
use rusqlite::{Connection, OptionalExtension};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) fn register(catalogue: &mut Catalogue) {
    catalogue.add(
        "set_area_mark",
        "Chooses the mark shown beside an Area's name: an icon from Turtle's palette in place of the first letter of its name, and a colour from Turtle's palette in place of the one Turtle derives from the Area's ID. Null goes back to the first letter, or to the derived colour. Returns the Area. Needs the Admin Role on it. A Personal Area keeps its own mark.",
        set_area_mark,
    );
}

/// An icon an Area's mark can show, named as Lucide names it. The web app
/// draws each from Lucide's file of that name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AreaIcon {
    BookOpen,
    NotebookPen,
    Library,
    FileText,
    Archive,
    Inbox,
    Bookmark,
    Newspaper,
    Briefcase,
    #[serde(rename = "building-2")]
    Building2,
    House,
    Store,
    Landmark,
    Users,
    Handshake,
    Contact,
    Rocket,
    Target,
    Flag,
    Trophy,
    Star,
    Heart,
    Lightbulb,
    Sparkles,
    Code,
    Terminal,
    Bug,
    Server,
    Database,
    Cpu,
    Wrench,
    Settings,
    Shield,
    Lock,
    Key,
    Scale,
    ChartColumn,
    ChartLine,
    ChartPie,
    Calculator,
    Wallet,
    Receipt,
    ShoppingCart,
    Package,
    Truck,
    Megaphone,
    Mail,
    MessageCircle,
    Calendar,
    Clock,
    GraduationCap,
    FlaskConical,
    Stethoscope,
    Palette,
    PenTool,
    Camera,
    Music,
    Globe,
    Map,
    Compass,
    Leaf,
    Sun,
    Coffee,
    Puzzle,
    Car,
    Shirt,
    Ham,
    Fence,
    Snowflake,
    Turtle,
}

/// A colour an Area's mark can have: the fills and letters of
/// `--color-area-1` to `--color-area-6` in the web app, in this order, which
/// are also the colours Turtle derives from an Area's ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AreaColor {
    Green,
    Blue,
    Sand,
    Red,
    Purple,
    Teal,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct NewAreaMark {
    pub area_id: String,
    /// The icon in place of the first letter; null or absent for the letter.
    #[serde(default)]
    pub icon: Option<AreaIcon>,
    /// The colour; null or absent for the one Turtle derives from the Area's ID.
    #[serde(default)]
    pub color: Option<AreaColor>,
}

/// What is chosen for an Area's mark; nothing for the letter and colour
/// Turtle gives it by itself.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Mark {
    pub icon: Option<AreaIcon>,
    pub color: Option<AreaColor>,
}

impl Mark {
    fn chosen(self) -> bool {
        self.icon.is_some() || self.color.is_some()
    }
}

pub fn set_area_mark(core: &Core, principal: &Principal, input: NewAreaMark) -> OpResult<Area> {
    areas::signed_in(principal)?;
    let db = core.db();
    let area = areas::readable_area(&db, principal, &input.area_id)?;
    if area.role < Role::Admin || area.partial {
        return Err(OpError::NotPermitted("Only an Admin of this Area can choose its mark.".into()));
    }
    if area.personal {
        return Err(OpError::NotPermitted("Your Personal Area keeps its own mark, a person, so it is told apart from the others.".into()));
    }
    let mark = Mark { icon: input.icon, color: input.color };
    store(&db, &area.id, mark)?;
    Ok(Area { icon: mark.icon, color: mark.color, ..area }.into())
}

fn store(db: &Connection, area_id: &str, mark: Mark) -> rusqlite::Result<()> {
    db.execute(
        "UPDATE areas SET icon = ?1, color = ?2 WHERE id = ?3",
        rusqlite::params![mark.icon.map(name_of), mark.color.map(name_of), area_id],
    )?;
    Ok(())
}

/// What is chosen for the Area's mark. A name the palettes no longer have
/// counts as no choice.
pub(super) fn mark_of(db: &Connection, area_id: &str) -> rusqlite::Result<Mark> {
    let stored: Option<(Option<String>, Option<String>)> = db
        .query_row("SELECT icon, color FROM areas WHERE id = ?1", [area_id], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?;
    let (icon, color) = stored.unwrap_or_default();
    Ok(Mark { icon: icon.as_deref().and_then(named), color: color.as_deref().and_then(named) })
}

/// The name a palette gives a value, as the operations and the Export write it.
fn name_of<T: Serialize>(value: T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => unreachable!("a palette value is written as its name"),
    }
}

/// The value of a palette with this name, if it has one.
fn named<T: for<'de> Deserialize<'de>>(name: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(name.to_string())).ok()
}

/// The file at the top of an Export of a whole Area that holds its mark.
pub(super) const FILE_NAME: &str = "_area.json";

/// The format of `_area.json` this Turtle writes and the newest it reads.
const FORMAT: u32 = 1;

/// What an Export writes into `_area.json`, and an import reads from it.
#[derive(Serialize, Deserialize)]
struct MarkFile {
    format: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<String>,
}

/// The content of `_area.json` for an Export of the whole Area, or none
/// when nothing is chosen, so that such an Export is what it was before.
pub(super) fn exported(db: &Connection, area_id: &str) -> rusqlite::Result<Option<String>> {
    let mark = mark_of(db, area_id)?;
    if !mark.chosen() {
        return Ok(None);
    }
    let file = MarkFile { format: FORMAT, icon: mark.icon.map(name_of), color: mark.color.map(name_of) };
    Ok(Some(format!("{}\n", serde_json::to_string_pretty(&file).expect("a mark is written as JSON"))))
}

/// Takes the mark an Export held for an import at the top of an Area, where
/// its Admin imports and nothing is chosen yet; anywhere else it is left as
/// it is, since the mark is no content. Answers what could not come across,
/// as sentences about `_area.json`.
pub(super) fn imported(core: &Core, principal: &Principal, area_id: &str, content: &[u8]) -> Result<Vec<String>, OpError> {
    let db = core.db();
    let area = areas::readable_area(&db, principal, area_id)?;
    let admin = permissions::role_on(&db, principal, &super::tree::root_of(&db, area_id)?)? == Some(Role::Admin);
    if !admin || area.personal || mark_of(&db, area_id)?.chosen() {
        return Ok(Vec::new());
    }
    let Ok(file) = serde_json::from_slice::<MarkFile>(content) else {
        return Ok(vec!["It could not be read, so the Area's mark was left as it is.".into()]);
    };
    if file.format > FORMAT {
        return Ok(vec!["It was written by a newer Turtle than this one, so the Area's mark was left as it is. Update Turtle and import again.".into()]);
    }
    let mut problems = Vec::new();
    let mark = Mark { icon: known(file.icon, "icon", &mut problems), color: known(file.color, "colour", &mut problems) };
    store(&db, area_id, mark)?;
    Ok(problems)
}

/// The palette value of this name, telling `problems` of a name the palette lacks.
fn known<T: for<'de> Deserialize<'de>>(name: Option<String>, what: &str, problems: &mut Vec<String>) -> Option<T> {
    let name = name?;
    let value = named(&name);
    if value.is_none() {
        problems.push(format!("Its {what} \"{name}\" is not one this Turtle offers, so the Area's mark has none chosen."));
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::areas::{create_area, get_area, list_areas, AreaId, NewArea};
    use crate::ops::accounts::Nothing;
    use crate::ops::testing::{fresh, give_role, member, personal_area};
    use serde_json::json;

    fn choose(core: &Core, by: &Principal, area_id: &str, icon: Option<AreaIcon>, color: Option<AreaColor>) -> Result<Area, OpError> {
        set_area_mark(core, by, NewAreaMark { area_id: area_id.into(), icon, color }).map(|reply| reply.output)
    }

    fn told(core: &Core, to: &Principal, area_id: &str) -> (Option<AreaIcon>, Option<AreaColor>) {
        let area = get_area(core, to, AreaId { id: area_id.into() }).unwrap().output;
        (area.icon, area.color)
    }

    #[test]
    fn a_new_area_has_no_mark_chosen() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area = create_area(&core, &grace, NewArea { name: "Engineering".into() }).unwrap().output;
        assert_eq!((area.icon, area.color), (None, None));
        assert_eq!(told(&core, &grace, &area.id), (None, None));
    }

    #[test]
    fn an_admin_of_an_area_chooses_its_icon_and_colour_and_goes_back_to_the_letter() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ken = member(&core, "Ken", false);
        let area = create_area(&core, &grace, NewArea { name: "Engineering".into() }).unwrap().output.id;
        give_role(&core, &area, &ken, Role::Read);

        let chosen = choose(&core, &grace, &area, Some(AreaIcon::Rocket), Some(AreaColor::Blue)).unwrap();
        assert_eq!((chosen.icon, chosen.color), (Some(AreaIcon::Rocket), Some(AreaColor::Blue)));
        // Everyone who reads the Area sees it, in the Area and in the list of Areas.
        assert_eq!(told(&core, &ken, &area), (Some(AreaIcon::Rocket), Some(AreaColor::Blue)));
        let listed = list_areas(&core, &ken, Nothing {}).unwrap().output.areas;
        let engineering = listed.iter().find(|listed| listed.id == area).unwrap();
        assert_eq!((engineering.icon, engineering.color), (Some(AreaIcon::Rocket), Some(AreaColor::Blue)));

        // The first letter again, keeping the colour.
        choose(&core, &grace, &area, None, Some(AreaColor::Blue)).unwrap();
        assert_eq!(told(&core, &ken, &area), (None, Some(AreaColor::Blue)));
        choose(&core, &grace, &area, None, None).unwrap();
        assert_eq!(told(&core, &ken, &area), (None, None));
    }

    #[test]
    fn only_an_admin_of_the_area_chooses_its_mark() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let ada = member(&core, "Ada", true);
        let writer = member(&core, "Ken", false);
        let reader = member(&core, "Dennis", false);
        let outsider = member(&core, "Linus", false);
        let area = create_area(&core, &grace, NewArea { name: "Engineering".into() }).unwrap().output.id;
        give_role(&core, &area, &writer, Role::Write);
        give_role(&core, &area, &reader, Role::Read);

        let table = [
            (&ada, Ok(())),
            (&writer, Err("not_permitted")),
            (&reader, Err("not_permitted")),
            (&outsider, Err("not_found")),
            (&Principal::Anonymous, Err("not_permitted")),
        ];
        for (principal, expected) in table {
            let outcome = choose(&core, principal, &area, Some(AreaIcon::Leaf), None);
            match expected {
                Ok(()) => assert_eq!(outcome.unwrap().icon, Some(AreaIcon::Leaf), "{principal:?}"),
                Err(kind) => assert_eq!(outcome.unwrap_err().kind(), kind, "{principal:?}"),
            }
        }
    }

    #[test]
    fn a_personal_area_keeps_its_own_mark() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let personal = personal_area(&core, &grace);
        assert_eq!(choose(&core, &grace, &personal, Some(AreaIcon::Star), None).unwrap_err().kind(), "not_permitted");
        assert_eq!(told(&core, &grace, &personal), (None, None));
    }

    #[test]
    fn only_icons_and_colours_of_the_palettes_are_taken() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area = create_area(&core, &grace, NewArea { name: "Engineering".into() }).unwrap().output.id;
        let catalogue = crate::ops::catalogue();
        for input in [
            json!({"area_id": area, "icon": "<svg onload=alert(1)>"}),
            json!({"area_id": area, "icon": "building2"}),
            json!({"area_id": area, "color": "#ff0000"}),
            json!({"area_id": area, "color": "var(--color-accent)"}),
        ] {
            assert_eq!(catalogue.call(&core, &grace, "set_area_mark", input.clone()).unwrap_err().kind(), "invalid_input", "{input}");
        }
        let answer = catalogue.call(&core, &grace, "set_area_mark", json!({"area_id": area, "icon": "building-2", "color": "teal"})).unwrap().output;
        assert_eq!((answer["icon"].clone(), answer["color"].clone()), (json!("building-2"), json!("teal")));
        assert_eq!(told(&core, &grace, &area), (Some(AreaIcon::Building2), Some(AreaColor::Teal)));
    }

    #[test]
    fn a_mark_file_of_a_newer_format_is_left_as_it_is() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area = create_area(&core, &grace, NewArea { name: "Engineering".into() }).unwrap().output.id;
        let problems = imported(&core, &grace, &area, br#"{"format": 2, "icon": "rocket", "color": "blue"}"#).unwrap();
        assert_eq!(problems, ["It was written by a newer Turtle than this one, so the Area's mark was left as it is. Update Turtle and import again."]);
        assert_eq!(told(&core, &grace, &area), (None, None));
    }

    #[test]
    fn a_stored_name_the_palettes_no_longer_have_counts_as_none_chosen() {
        let core = fresh();
        let grace = member(&core, "Grace", false);
        let area = create_area(&core, &grace, NewArea { name: "Engineering".into() }).unwrap().output.id;
        core.db().execute("UPDATE areas SET icon = 'unicorn', color = 'magenta' WHERE id = ?1", [&area]).unwrap();
        assert_eq!(told(&core, &grace, &area), (None, None));
    }
}
