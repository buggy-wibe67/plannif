// Scénario V2.3 : création des groupes → affectations → alignement → génération →
// validation → sauvegarde → réouverture. Base de test temporaire (voir playwright.config.ts).

import { expect, test, type Page } from "@playwright/test";

test.describe.configure({ mode: "serial" });

const PROJECT = `Collège Groupes ${Date.now()}`;
let page: Page;

test.beforeAll(async ({ browser }) => {
  page = await browser.newPage();
  await page.goto("/");
});

test.afterAll(async () => {
  await page.close();
});

const nav = (label: string) => page.locator("nav").getByRole("button", { name: label, exact: true });
const lessons = () => page.locator(".tt-lesson");
const form = () => page.locator(".inline-form").last();
/** Choisit la classe affichée (les options portent une marque d'état : « 5A ✓ »). */
async function showClass(name: string) {
  const select = page.getByLabel("Classe", { exact: true });
  const value = await select.locator("option", { hasText: new RegExp(`^${name}\\b`) }).first().getAttribute("value");
  await select.selectOption(value!);
}
/** Ligne d'un tableau dont la première cellule commence par `name`. */
const row = (name: string) => page.locator("tr").filter({ has: page.locator("td:first-child", { hasText: new RegExp(`^${name}`) }) }).first();

async function teacher(name: string, short: string) {
  await page.getByRole("button", { name: "Ajouter un professeur" }).click();
  await page.getByPlaceholder("Mme Martin", { exact: true }).fill(name);
  await page.getByPlaceholder("MAR", { exact: true }).fill(short);
  await page.locator("label.chip", { hasText: "LV2" }).locator("input").check();
  await page.locator("section.card").getByRole("button", { name: "Enregistrer", exact: true }).click();
  await expect(page.getByRole("cell", { name, exact: true })).toBeVisible();
}

async function newGroup(name: string, short: string, pops: string[]) {
  await page.getByRole("button", { name: "Nouveau groupe" }).click();
  await form().getByLabel("Nom du groupe").fill(name);
  await form().getByLabel("Libellé court").fill(short);
  for (const p of pops) await form().getByLabel(p, { exact: true }).check();
  await form().getByRole("button", { name: "Enregistrer" }).click();
  await expect(row(name)).toBeVisible();
}

test("création des groupes", async () => {
  await nav("Projets").click();
  await page.getByRole("button", { name: "Nouveau projet" }).click();
  await page.getByPlaceholder("Collège Jean Moulin", { exact: true }).fill(PROJECT);
  const counts = page.locator(".level-count input");
  await counts.nth(0).fill("0");
  await counts.nth(1).fill("2");
  await counts.nth(2).fill("0");
  await counts.nth(3).fill("0");
  await page.getByLabel("Pas de cours le mercredi après-midi").check();
  await page.getByRole("button", { name: "Créer le projet" }).click();
  await expect(page.locator(".sidebar-project-name")).toHaveText(PROJECT);

  await nav("Professeurs").click();
  await teacher("Mme Lopez", "LOP");
  await teacher("M. Weber", "WEB");

  // Assistant : chaque classe est dédoublée en deux populations complémentaires.
  await nav("Groupes").click();
  await page.getByRole("button", { name: "Dédoubler" }).click();
  await expect(row("5A gr1")).toBeVisible();
  await page.getByLabel("Classe à dédoubler").selectOption({ label: "5B" });
  await page.getByRole("button", { name: "Dédoubler" }).click();
  await expect(row("5B gr2")).toBeVisible();
  // Effectifs facultatifs : inconnus tant qu'ils ne sont pas saisis.
  await page.getByLabel("Effectif de 5A gr1").fill("12");
  await page.getByLabel("Effectif de 5A gr1").blur();
  await expect(page.locator(".history-buttons button").nth(0)).toHaveAttribute("title", /Modification d'une population/);

  // Groupes de langue réunissant des populations des deux classes.
  await newGroup("Espagnol", "ESP", ["5A gr1", "5B gr1"]);
  await newGroup("Allemand", "ALL", ["5A gr2", "5B gr2"]);
  const esp = row("Espagnol");
  await expect(esp).toContainText("5A, 5B");
  await expect(esp).toContainText("5A gr1, 5B gr1"); // partage des élèves avec les demi-groupes
  await expect(esp.locator("td").nth(3)).toHaveText("inconnu"); // 5B gr1 sans effectif : jamais 0
});

test("affectations : répartition explicite de la LV2 entre classe entière et groupes", async () => {
  const card = page.locator("section.card", { hasText: "Répartir une matière" });
  for (const cls of ["5A", "5B"]) {
    await card.getByLabel("Classe à répartir").selectOption({ label: cls });
    await card.getByLabel("Matière à répartir").selectOption({ label: "LV2" });
    await card.getByLabel("Volume classe entière").fill("0h");
    if (cls === "5A") {
      for (const [g, t] of [
        ["Espagnol", "Mme Lopez"],
        ["Allemand", "M. Weber"],
      ]) {
        await card.getByLabel(`Répartir vers ${g}`).check();
        await card.getByLabel(`Volume ${g}`).fill("2h30");
        await card.getByLabel(`Professeur ${g}`).selectOption({ label: t });
      }
    }
    await card.getByRole("button", { name: "Appliquer la répartition" }).click();
    await expect(page.locator(".history-buttons button").nth(0)).toHaveAttribute("title", /Répartition classe entière/);
  }
  // Chaque élève reçoit 2h30 de LV2, sans doublement.
  const hours = page.locator("section.card", { hasText: "Heures reçues par population" });
  await expect(hours.locator("tr", { hasText: "LV2" }).first()).not.toContainText("5h");
  await expect(row("Espagnol")).toContainText("LV2 2h30");
});

test("alignement de la barrette de langues", async () => {
  await page.getByRole("button", { name: "Nouvel alignement" }).click();
  const f = form();
  await f.getByLabel("Nom de l'alignement").fill("Barrette LV2");
  await f.getByRole("button", { name: "Ajouter un enseignement" }).click();
  await f.getByRole("button", { name: "Ajouter un enseignement" }).click();
  await f.getByLabel("Public 1").selectOption({ label: "Espagnol" });
  await f.getByLabel("Matière 1").selectOption({ label: "LV2" });
  await f.getByLabel("Public 2").selectOption({ label: "Espagnol" });
  await f.getByLabel("Matière 2").selectOption({ label: "LV2" });
  // Contradiction expliquée avant l'enregistrement.
  await expect(f.locator(".issue-error").first()).toContainText("figure deux fois");
  await f.getByLabel("Public 2").selectOption({ label: "Allemand" });
  await expect(f.locator(".issue-error")).toHaveCount(0);
  await f.getByLabel("Nombre de séances").fill("2");
  await f.getByRole("button", { name: "Enregistrer" }).click();
  await expect(row("Barrette LV2")).toContainText("0 / 2");
});

test("génération et validation", async () => {
  await nav("Emplois du temps").click();
  await page.getByRole("button", { name: "Générer…" }).click();
  await page.getByLabel(/Toutes les classes/).check();
  await page.getByRole("button", { name: "Lancer la génération" }).click();
  await expect(page.getByRole("button", { name: "Accepter la proposition" })).toBeVisible({ timeout: 60_000 });
  await page.getByRole("button", { name: "Accepter la proposition" }).click();
  await expect(lessons().first()).toBeVisible();
  // Vue classe : les cours des groupes de langue sont identifiés et alignés.
  await showClass("5A");
  await expect(page.locator(".tt-group-tag", { hasText: "ESP" }).first()).toBeAttached();
  await expect(page.locator(".tt-lesson.aligned").first()).toBeAttached();
  // Filtre par population : 5A gr1 ne suit pas l'allemand.
  await page.getByLabel("Filtrer par population ou groupe").selectOption({ label: "population 5A gr1" });
  await expect(page.locator(".tt-group-tag", { hasText: "ALL" })).toHaveCount(0);
  await page.getByLabel("Filtrer par population ou groupe").selectOption({ label: "toute la classe" });
  // Vue par groupe.
  await page.getByRole("button", { name: "Groupe", exact: true }).click();
  await page.getByLabel("Groupe", { exact: true }).selectOption({ label: "Allemand" });
  await expect(page.locator(".tt-group-tag", { hasText: "ESP" })).toHaveCount(0);
  await page.getByRole("button", { name: "Classe", exact: true }).click();
  // Validation : aucune contrainte obligatoire violée ; séances alignées complètes.
  await nav("Validation").click();
  const planning = page.getByRole("region", { name: "Contraintes obligatoires" });
  await expect(planning.getByText("Toutes les contraintes obligatoires des classes sont respectées.")).toBeVisible();
  await expect(page.locator(".issue-code", { hasText: /^ALIGNEMENT_/ })).toHaveCount(0);
});

test("sauvegarde et réouverture avec groupes", async () => {
  await nav("Emplois du temps").click();
  await showClass("5B");
  const before = await lessons().allTextContents();
  await page.locator(".sidebar-project").getByRole("button", { name: "Enregistrer" }).click();
  await expect(page.locator(".dirty")).toHaveCount(0);
  await nav("Projets").click();
  await page.getByRole("button", { name: "Fermer le projet" }).click();
  await page.locator("tr", { hasText: PROJECT }).getByRole("button", { name: "Ouvrir" }).click();
  await nav("Emplois du temps").click();
  await showClass("5B");
  await expect.poll(async () => lessons().allTextContents()).toEqual(before);
  await nav("Groupes").click();
  await expect(row("Espagnol")).toContainText("LV2 2h30");
  await expect(row("Barrette LV2")).toContainText("2 / 2");
  await expect(page.getByLabel("Effectif de 5A gr1")).toHaveValue("12");
});
