use super::{semantics::mount, *};
use gtk4::ffi::{self, GtkAccessibleRelation as Kind};

fn days(rows: &str, actions: Vec<Action>) -> Vec<Frame> {
    let plan = contract::compile(&format!(
        r#"component App:
  state total = 200
  action forget:
    total = -1
  view:
    column width=240 height=300:
      button "Forget" press=forget height=20
{rows}"#
    ))
    .unwrap();
    exact_linux_api::describe(tempfile::tempdir().unwrap().path(), &plan, false).unwrap();
    let host = Host::boot(plan, "/", (), (), (240, 300)).unwrap();
    replies(host, actions)
}

fn facts(frame: &Frame, name: &str) -> exact_core_engine::WidgetFacts {
    let found = frame.controls.iter().find(|c| c.name == name);
    let c = found.unwrap_or_else(|| panic!("missing {name}"));
    c.meta.widget.as_deref().cloned().unwrap_or_default()
}

#[test]
fn an_option_has_its_own_numbers_or_those_of_its_virtualized_row() {
    let frames = days(
        r#"      column role="listbox" aria-label="Days":
        row role="option" aria-label="Day 3" aria-posinset=3 aria-setsize=total height=20
      list role="listbox" aria-label="Years" virtualized=true estimated-item-height=20 height=200:
        for i in range(500) key=i:
          row role="option" aria-label=`Year ${i}` height=20
"#,
        vec![Action::End],
    );
    let day = facts(&frames[0], "Day 3");
    assert_eq!((day.position, day.size), (3, 200));
    let year = facts(&frames[0], "Year 2");
    assert_eq!((year.position, year.size), (3, 500));
}

fn relation(widget: &Widget, relation: Kind, value: i32) -> bool {
    // GTK returns the value that differs, or null.
    let wrong: Option<glib::GString> = unsafe {
        glib::translate::from_glib_full(ffi::gtk_test_accessible_check_relation(
            widget.upcast_ref::<gtk4::Accessible>().as_ptr(),
            relation,
            value,
        ))
    };
    wrong.is_none()
}

#[gtk4::test]
#[ignore = "requires a GTK display"]
fn gtk_has_the_numbers_of_an_own_grid_until_the_app_removes_them() {
    let mut frames = days(
        r#"      column role="grid" aria-label="Month" aria-rowcount=200 aria-colcount=7 aria-multiselectable=true aria-readonly=true aria-roledescription="calendar":
        row role="row" aria-label="Week" aria-rowindex=12 aria-posinset=3 aria-setsize=200:
          text "4" role="gridcell" aria-label="Fourth" aria-colindex=5
"#,
        vec![Action::End],
    );
    let controls = &mut frames[0].controls;
    let mut check = |name: &str, relations: &[(Kind, gtk4::AccessibleRelation, i32)]| {
        let c = controls.iter_mut().find(|c| c.name == name).unwrap();
        let mut native = mount(c);
        for &(kind, _, value) in relations {
            assert!(relation(&native.widget, kind, value), "{name}: {kind}");
        }
        let properties = [
            gtk4::AccessibleProperty::MultiSelectable,
            gtk4::AccessibleProperty::ReadOnly,
            gtk4::AccessibleProperty::RoleDescription,
        ];
        let has = |native: &Native| {
            properties.map(|p| gtk4::test_accessible_has_property(&native.widget, p))
        };
        assert_eq!(has(&native), [name == "Month"; 3], "{name}");
        c.meta.widget = None;
        native.apply(c, 0, &mut Default::default());
        for &(_, kind, _) in relations {
            let left = gtk4::test_accessible_has_relation(&native.widget, kind);
            assert!(!left, "{name}: {kind:?}");
        }
        assert_eq!(has(&native), [false; 3], "{name}");
    };
    use gtk4::AccessibleRelation as Has;
    check(
        "Month",
        &[
            (ffi::GTK_ACCESSIBLE_RELATION_ROW_COUNT, Has::RowCount, 200),
            (ffi::GTK_ACCESSIBLE_RELATION_COL_COUNT, Has::ColCount, 7),
        ],
    );
    check(
        "Week",
        &[
            (ffi::GTK_ACCESSIBLE_RELATION_ROW_INDEX, Has::RowIndex, 12),
            (ffi::GTK_ACCESSIBLE_RELATION_POS_IN_SET, Has::PosInSet, 3),
            (ffi::GTK_ACCESSIBLE_RELATION_SET_SIZE, Has::SetSize, 200),
        ],
    );
    check(
        "Fourth",
        &[(ffi::GTK_ACCESSIBLE_RELATION_COL_INDEX, Has::ColIndex, 5)],
    );
}
