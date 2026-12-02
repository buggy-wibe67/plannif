// V2.3.1 : salles autorisées des groupes, séance alignée depuis la grille, pénurie de
// salles démontrée avant génération. Base de test temporaire.

import { expect, test, type Page } from "@playwright/test";

test.describe.configure({ mode: "serial" });

let page: Page;
const SHORTAGE = `Collège Pénurie ${Date.now()}`;

test.beforeAll(async ({ browser }) => {
  page = await browser.newPage();
  await page.goto("/");
});

test.afterAll(async () => {
  await page.close();
});

const nav = (label: string) => page.locator("nav").getByRole("button", { name: label, exact: true });
const undoBtn = () => page.locator(".history-buttons button").nth(0);
const row = (name: string) => page.locator("tr").filter({ has: page.locator("td:first-child", { hasText: new RegExp(`^${name}`) }) }).first();

test("salles autorisées d'un enseignement de groupe", async () => {
  await nav("Projets").click();
  await page.getByRole("button", { name: "Démonstration avec groupes" }).click();
  await expect(page.locator(".sidebar-project-name")).toHaveText(/groupes/);
  await nav("Groupes").click();
  await row("5A gr1").getByRole("button", { name: "enseignements" }).click();
  const svt = page.locator(".teachings tbody tr", { hasText: "SVT" }).filter({ has: page.getByRole("button", { name: "modifier" }) }).first();
  await expect(svt).toContainText("toutes les salles compatibles");
  await svt.getByRole("button", { name: "modifier" }).click();
  const label = "Salles SVT 5A gr1";
  await expect(page.getByLabel(`${label} : aucune restriction`)).toBeChecked();
  await page.getByLabel(`${label} : salles choisies`).check();
  await expect(page.getByText("Cochez au moins une salle")).toBeVisible();
  // Explication des incompatibilités, d'après le moteur.
  const s1 = page.locator(".room-choices li", { hasText: "Salle 1" });
  await expect(s1).toContainText("incompatible : type « ordinaire »");
  await expect(page.getByLabel(`${label} : Salle 1`)).toBeDisabled();
  // Case contrôlée par le moteur : son état change après la réponse.
  await page.getByLabel(`${label} : Laboratoire 1`).click();
  await expect(page.getByLabel(`${label} : Laboratoire 1`)).toBeChecked();
  await expect(undoBtn()).toHaveAttribute("title", /Salles autorisées d'un enseignement de groupe/);
  await expect(page.locator(".teachings tbody tr", { hasText: "SVT" }).filter({ hasText: "LAB1" }).first()).toBeVisible();
  // Annuler / rétablir.
  await page.keyboard.press("Control+z");
  await expect(page.locator(".teachings tbody tr", { hasText: "SVT" }).filter({ hasText: "toutes les salles compatibles" }).first()).toBeVisible();
  await page.keyboard.press("Control+y");
  await expect(page.locator(".teachings tbody tr", { hasText: "SVT" }).filter({ hasText: "LAB1" }).first()).toBeVisible();
  // Sauvegarde et réouverture.
  const name = (await page.locator(".sidebar-project-name").textContent())!;
  await page.locator(".sidebar-project").getByRole("button", { name: "Enregistrer" }).click();
  await expect(page.locator(".dirty")).toHaveCount(0);
  await nav("Projets").click();
  await page.getByRole("button", { name: "Fermer le projet" }).click();
  await page.locator("tr", { hasText: name }).first().getByRole("button", { name: "Ouvrir" }).click();
  await nav("Groupes").click();
  await row("5A gr1").getByRole("button", { name: "enseignements" }).click();
  await expect(page.locator(".teachings tbody tr", { hasText: "SVT" }).filter({ hasText: "LAB1" }).first()).toBeVisible();
});

test("séance alignée placée depuis la grille, en une seule action", async () => {
  await nav("Emplois du temps").click();
  const lessons = page.locator(".tt-lesson");
  const total = await lessons.count();
  // Tout est placé : une séance de plus est refusée, avec l'explication.
  await page.getByRole("button", { name: "Séance alignée…" }).click();
  let dialog = page.getByRole("dialog");
  await expect(dialog.locator("table.aligned-preview tbody tr")).toHaveCount(2);
  await expect(dialog.locator("table.aligned-preview thead")).toContainText("Professeur");
  await expect(dialog.locator("table.aligned-preview thead")).toContainText("Salle");
  await expect(dialog.locator(".error-text")).toContainText("Impossible à cette position");
  await expect(dialog.getByRole("button", { name: "Placer la séance alignée" })).toBeDisabled();
  await dialog.getByRole("button", { name: "Annuler" }).click();
  // Supprimer une séance alignée (toute la séance) en notant sa position.
  await page.locator(".tt-lesson.aligned").first().click();
  dialog = page.getByRole("dialog");
  const day = await dialog.getByLabel("Jour").inputValue();
  const start = await dialog.getByLabel("Début").inputValue();
  await dialog.getByRole("button", { name: "Supprimer" }).click();
  await page.getByRole("button", { name: "Supprimer" }).last().click();
  // Toute la séance alignée (ses deux cours, visibles dans la vue de 5A) est supprimée.
  await expect(lessons).toHaveCount(total - 2);
  const afterDelete = await lessons.count();
  // La replacer depuis la grille : aperçu (groupes, matières, professeurs, salles,
  // durée, semaines), puis création atomique.
  await page.getByRole("button", { name: "Séance alignée…" }).click();
  dialog = page.getByRole("dialog");
  await dialog.getByLabel("Jour").selectOption(day);
  await dialog.getByLabel("Début").selectOption(start);
  const options = await dialog.getByLabel("Alignement").locator("option").allTextContents();
  let found = false;
  for (const o of options) {
    await dialog.getByLabel("Alignement").selectOption({ label: o });
    if (await dialog.getByRole("button", { name: "Placer la séance alignée" }).isEnabled({ timeout: 2_000 }).catch(() => false)) {
      await expect(dialog.getByText(/Vérifié/)).toBeVisible();
      found = true;
      break;
    }
  }
  expect(found).toBe(true);
  await expect(dialog).toContainText("durée 1h");
  await expect(dialog).toContainText(/toutes les semaines/i);
  await expect(dialog.locator("select[aria-label^='Salle de']").first()).not.toHaveValue("");
  await dialog.getByRole("button", { name: "Placer la séance alignée" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(undoBtn()).toHaveAttribute("title", /Ajout d'une séance alignée/);
  const afterAdd = await lessons.count();
  expect(afterAdd).toBeGreaterThan(afterDelete);
  // Une seule action : un seul « annuler » retire tous ses cours.
  await undoBtn().click();
  await expect(lessons).toHaveCount(afterDelete);
  await page.locator(".history-buttons button").nth(1).click();
  await expect(lessons).toHaveCount(afterAdd);
});

test("pénurie de gymnase démontrée avant la génération", async () => {
  await page.locator(".sidebar-project").getByRole("button", { name: "Enregistrer" }).click();
  await expect(page.locator(".dirty")).toHaveCount(0);
  await nav("Projets").click();
  await page.getByRole("button", { name: "Nouveau projet" }).click();
  await page.getByPlaceholder("Collège Jean Moulin", { exact: true }).fill(SHORTAGE);
  const counts = page.locator(".level-count input");
  await counts.nth(0).fill("12");
  for (const i of [1, 2, 3]) await counts.nth(i).fill("0");
  await page.getByLabel("Pas de cours le mercredi après-midi").check();
  await page.getByRole("button", { name: "Créer le projet" }).click();
  await expect(page.locator(".sidebar-project-name")).toHaveText(SHORTAGE);
  await nav("Salles").click();
  await page.getByRole("button", { name: "Ajouter une salle" }).click();
  await page.getByPlaceholder("Salle 12").fill("Gymnase");
  await page.getByPlaceholder("S12").fill("GYM");
  await page.locator("section.card select").first().selectOption("sports");
  await page.locator("section.card").getByRole("button", { name: "Enregistrer", exact: true }).click();
  await page.getByLabel("EPS : Installation sportive").click();
  await expect(page.getByLabel("EPS : Installation sportive")).toBeChecked();
  await page.getByLabel("Mode avec salles").click();
  await nav("Emplois du temps").click();
  await page.getByRole("button", { name: "Générer…" }).click();
  // Une classe seule tient dans le gymnase : aucun problème pour ce périmètre.
  await expect(page.getByRole("dialog")).toContainText("Aucun problème détecté");
  await page.getByLabel(/Toutes les classes/).check();
  // 12 classes × 4h d'EPS = 96h sur le cycle pour 80h d'ouverture du seul gymnase.
  const msg = page.getByRole("dialog").locator(".issue", { hasText: "SALLE_CAPACITE_INSUFFISANTE" }).or(page.getByRole("dialog").getByText(/Salle Gymnase : 96h à placer/));
  await expect(msg.first()).toBeVisible();
  await expect(page.getByRole("dialog")).toContainText("pour 80h");
  await expect(page.getByRole("dialog")).toContainText("Insuffisance démontrée");
  await expect(page.getByRole("dialog")).toContainText("EPS 6A");
  // Laisser un projet enregistré aux fichiers de tests suivants (serveur partagé).
  await page.getByRole("dialog").getByRole("button", { name: "Fermer" }).click();
  await page.locator(".sidebar-project").getByRole("button", { name: "Enregistrer" }).click();
  await expect(page.locator(".dirty")).toHaveCount(0);
});
