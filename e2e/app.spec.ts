// Parcours principal de l'interface : professeur et affectation, génération, aperçu et
// acceptation, déplacement invalide refusé, annuler / rétablir, sauvegarde et réouverture.
// Les tests s'enchaînent sur le même projet (serveur et base de test uniques).

import { expect, test, type Page } from "@playwright/test";

test.describe.configure({ mode: "serial" });

const PROJECT = `Collège E2E ${Date.now()}`;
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
const undoBtn = () => page.locator(".history-buttons button").nth(0);
const redoBtn = () => page.locator(".history-buttons button").nth(1);

test("création d'un projet, d'un professeur et affectation", async () => {
  await page.getByRole("button", { name: "Nouveau projet" }).click();
  await page.getByPlaceholder("Collège Jean Moulin").fill(PROJECT);
  const counts = page.locator(".level-count input");
  await counts.nth(0).fill("1");
  await counts.nth(1).fill("0");
  await counts.nth(2).fill("0");
  await counts.nth(3).fill("0");
  await page.getByLabel("Pas de cours le mercredi après-midi").check();
  await page.getByRole("button", { name: "Créer le projet" }).click();
  await expect(page.locator(".sidebar-project-name")).toHaveText(PROJECT);
  await expect(undoBtn()).toBeDisabled();

  await nav("Professeurs").click();
  await page.getByRole("button", { name: "Ajouter un professeur" }).click();
  await page.getByPlaceholder("Mme Martin", { exact: true }).fill("Mme Essai");
  await page.getByPlaceholder("MAR", { exact: true }).fill("ESS");
  await page.locator("label.chip", { hasText: "Français" }).locator("input").check();
  await page.locator("section.card").getByRole("button", { name: "Enregistrer", exact: true }).click();
  await expect(page.getByRole("cell", { name: "Mme Essai", exact: true })).toBeVisible();

  await nav("Affectations").click();
  const select = page.getByLabel("Professeur de Français en 6A");
  await select.selectOption({ label: "ESS" });
  await expect(select).toHaveValue(/\d+/);
  await expect(undoBtn()).toBeEnabled();
  await expect(undoBtn()).toHaveAttribute("title", /Modification d'une affectation/);
});

test("génération, aperçu comparatif et acceptation", async () => {
  await nav("Emplois du temps").click();
  await expect(lessons()).toHaveCount(0);
  await page.getByRole("button", { name: "Générer…" }).click();
  await page.getByRole("button", { name: "Lancer la génération" }).click();
  await expect(page.getByRole("button", { name: "Accepter la proposition" })).toBeVisible({ timeout: 60_000 });
  // Résultat explicite et comparaison chiffrée.
  await expect(page.locator(".outcome-kind")).toHaveText("Solution complète valide");
  const cmp = page.getByRole("table", { name: "Comparaison du planning actuel et de la proposition" });
  await expect(cmp).toBeVisible();
  await expect(cmp.getByText("Trous des classes")).toBeVisible();
  await expect(cmp.getByText("Score des préférences")).toBeVisible();
  // Aperçu : le planning actuel reste vide tant que la proposition n'est pas acceptée.
  await page.getByRole("button", { name: "Voir la proposition" }).click();
  await expect(page.locator(".preview-banner")).toContainText("Aperçu de la proposition");
  await expect(lessons().first()).toBeVisible();
  await page.getByRole("button", { name: "Revenir au planning actuel" }).click();
  await expect(lessons()).toHaveCount(0);
  await page.getByRole("button", { name: "L'afficher" }).click();
  await page.locator(".preview-compare summary").click();
  await expect(page.locator(".preview-compare table")).toBeVisible();
  await page.locator(".preview-banner").getByRole("button", { name: "Accepter", exact: true }).click();
  await expect(page.locator(".preview-banner")).toHaveCount(0);
  await expect(lessons().first()).toBeVisible();
  await expect(page.locator(".dirty")).toBeVisible();
  await expect(undoBtn()).toHaveAttribute("title", /Acceptation d'une génération/);
});

test("déplacement invalide refusé", async () => {
  const all = lessons();
  const n = await all.count();
  expect(n).toBeGreaterThan(2);
  // Cherche deux cours de jours différents et déplace le premier sur le second.
  const boxes = [];
  for (let i = 0; i < n; i++) boxes.push({ i, box: (await all.nth(i).boundingBox())!, title: await all.nth(i).getAttribute("title") });
  const a = boxes[0];
  const b = boxes.find((x) => Math.abs(x.box.x - a.box.x) > 50)!;
  const before = await page.locator(".tt").innerHTML();
  await page.mouse.move(a.box.x + a.box.width / 2, a.box.y + 5);
  await page.mouse.down();
  await page.mouse.move(a.box.x + a.box.width / 2 + 20, a.box.y + 25, { steps: 5 });
  await page.mouse.move(b.box.x + b.box.width / 2, b.box.y + 5, { steps: 10 });
  await page.mouse.up();
  await expect(page.locator(".toast-error")).toContainText("Modification refusée");
  // Le planning n'a pas changé.
  await expect.poll(async () => page.locator(".tt").innerHTML()).toBe(before);
  await expect(undoBtn()).toHaveAttribute("title", /Acceptation d'une génération/);
});

test("annuler / rétablir (boutons et raccourcis)", async () => {
  const n = await lessons().count();
  await undoBtn().click();
  await expect(lessons()).toHaveCount(0);
  await expect(redoBtn()).toBeEnabled();
  await expect(redoBtn()).toHaveAttribute("title", /Acceptation d'une génération/);
  await redoBtn().click();
  await expect(lessons()).toHaveCount(n);
  // Raccourcis clavier.
  await page.locator("body").click({ position: { x: 5, y: 5 } });
  await page.keyboard.press("Control+z");
  await expect(lessons()).toHaveCount(0);
  await page.keyboard.press("Control+Shift+z");
  await expect(lessons()).toHaveCount(n);
  // Retour avant l'affectation : le professeur n'est plus affecté.
  await page.keyboard.press("Control+z");
  await page.keyboard.press("Control+z");
  await nav("Affectations").click();
  await expect(page.getByLabel("Professeur de Français en 6A")).toHaveValue("");
  await page.keyboard.press("Control+y");
  await expect(page.getByLabel("Professeur de Français en 6A")).not.toHaveValue("");
  await page.keyboard.press("Control+y");
  await nav("Emplois du temps").click();
  await expect(lessons()).toHaveCount(n);
});

test("sauvegarde et réouverture", async () => {
  const n = await lessons().count();
  await page.locator(".sidebar-project").getByRole("button", { name: "Enregistrer" }).click();
  await expect(page.locator(".dirty")).toHaveCount(0);
  await nav("Projets").click();
  await page.getByRole("button", { name: "Fermer le projet" }).click();
  await expect(page.locator(".sidebar-project")).toHaveCount(0);
  await page.locator("tr", { hasText: PROJECT }).getByRole("button", { name: "Ouvrir" }).click();
  await expect(page.locator(".sidebar-project-name")).toHaveText(PROJECT);
  await expect(undoBtn()).toBeDisabled();
  await nav("Emplois du temps").click();
  await expect(lessons()).toHaveCount(n);
  // Rechargement complet de la page : l'état est relu depuis le moteur.
  await page.reload();
  await expect(page.locator(".sidebar-project-name")).toHaveText(PROJECT);
  await nav("Professeurs").click();
  await expect(page.getByRole("cell", { name: "Mme Essai", exact: true })).toBeVisible();
});
