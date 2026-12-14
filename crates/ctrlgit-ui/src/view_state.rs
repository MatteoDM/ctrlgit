//! What egui keeps of a repository's view by its root, in its memory: the branch folders and
//! remote groups open in the sidebar, the sections of the changes panel. A repository whose tab
//! closes forgets it, as it forgets the rest of its view: opened again, it starts as at first
//! (Matteo's decision D5, 14/12/2026). egui lists none of its ids, so each of those ids takes the
//! root with its generation ([`of`]), which closing the tab moves on ([`forget`]).

/// The id of a root's generation, in egui's memory.
fn generation_id(root: &str) -> egui::Id {
    egui::Id::unique(("ctrlgit_view_generation", root))
}

/// `root` and the generation of its view, for the ids of what egui keeps of it. One read of
/// egui's memory: drawn every frame, for the folders and sections shown only.
pub fn of<'a>(ctx: &egui::Context, root: &'a str) -> (&'a str, u64) {
    let generation = ctx.data(|d| d.get_temp::<u64>(generation_id(root)).unwrap_or(0));
    (root, generation)
}

/// Forgets what egui kept of `root`'s view: its tab closed. What was stored under the previous
/// generation stays in egui's memory, unread (a few flags, until the window closes).
pub fn forget(ctx: &egui::Context, root: &str) {
    ctx.data_mut(|d| {
        let id = generation_id(root);
        let next = d.get_temp::<u64>(id).unwrap_or(0) + 1;
        d.insert_temp(id, next);
    });
}
