//! Contraintes liées aux professeurs (V2).

use super::{Constraint, ConstraintKind, Context};
use crate::issues::{codes, Issue};

/// Affectations cohérentes : le professeur affecté existe et enseigne la matière.
pub struct Assignments;

impl Constraint for Assignments {
    fn id(&self) -> &'static str {
        "assignments"
    }
    fn label(&self) -> &'static str {
        "Affectations compatibles avec les matières des professeurs"
    }
    fn kind(&self) -> ConstraintKind {
        ConstraintKind::Hard
    }
    fn check(&self, ctx: &Context, out: &mut Vec<Issue>) {
        for class in &ctx.project.classes {
            for (&sid, &tid) in &class.assignments {
                let subject = ctx.subject_name(sid);
                match ctx.teachers.get(&tid) {
                    None => out.push(
                        Issue::error(codes::REFERENCE_INVALIDE, format!("{} : l'enseignement de {} est affecté à un professeur inexistant.", class.name, subject))
                            .class(class.id)
                            .subject(sid),
                    ),
                    Some(t) if !t.teaches(sid) => out.push(
                        Issue::error(
                            codes::AFFECTATION_INCOMPATIBLE,
                            format!(
                                "{} : {} est affecté(e) en {} mais cette matière ne figure pas parmi ses matières. Ajoutez-la à ses matières ou choisissez un autre professeur.",
                                class.name, t.name, subject
                            ),
                        )
                        .class(class.id)
                        .subject(sid)
                        .teacher(tid),
                    ),
                    Some(_) => {}
                }
            }
        }
    }
}
