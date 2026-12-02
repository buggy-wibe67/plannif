// Scénario V2.2 : salles → besoins → affectation et génération → conflits → sauvegarde → réouverture.

import { expect, test, type Page } from "@playwright/test";

test.describe.configure({ mode: "serial" });

const PROJECT = `Collège Salles ${Date.now()}`;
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

test("création des salles et des besoins", async () => {
  // Le serveur de test peut déjà avoir un projet ouvert (autre fichier de tests).
  await nav("Projets").click();
  await page.getByRole("button", { name: "Nouveau projet" }).click();
  await page.getByPlaceholder("Collège Jean Moulin", { exact: true }).fill(PROJECT);
  const counts = page.locator(".level-count input");
  await counts.nth(0).fill("2");
  for (const i of [1, 2, 3]) await counts.nth(i).fill("0");
  await page.getByRole("button", { name: "Créer le projet" }).click();
  await expect(page.locator(".sidebar-project-name")).toHaveText(PROJECT);

  // Effectif connu pour 6A, inconnu pour 6B.
  await nav("Classes").click();
  const eff = page.getByLabel("Effectif de 6A");
  await eff.fill("28");
  await eff.press("Enter");
  await expect(page.locator(".history-buttons button").nth(0)).toHaveAttribute("title", /Modification d'un effectif/);
  await expect(page.getByLabel("Effectif de 6B")).toHaveValue("");

  // Une salle de sciences trop petite, puis trois salles ordinaires en série.
  await nav("Salles").click();
  await page.getByRole("button", { name: "Ajouter une salle" }).click();
  await page.getByPlaceholder("Salle 12").fill("Labo");
  await page.getByPlaceholder("S12").fill("LAB");
  await page.locator("section.card select").first().selectOption("science");
  await page.getByPlaceholder("inconnue").fill("24");
  await page.locator("section.card").getByRole("button", { name: "Enregistrer", exact: true }).click();
  await expect(page.getByRole("cell", { name: "LAB Labo" })).toBeVisible();
  await page.getByRole("button", { name: "Ajouter une salle" }).click();
  await page.locator("details.series summary").click();
  await page.getByLabel("Nombre de salles").fill("3");
  await page.getByRole("button", { name: /^Créer Salle 1/ }).click();
  for (const n of [1, 2, 3]) await expect(page.getByRole("cell", { name: `Salle ${n}` })).toBeVisible();

  // Besoin : sciences en salle de sciences ; mode avec salles.
  // Cases contrôlées par le moteur : l'état change après la réponse.
  await page.getByLabel("SVT et physique-chimie : Sciences").click();
  await expect(page.getByLabel("SVT et physique-chimie : Sciences")).toBeChecked();
  await page.getByLabel("Mode avec salles").click();
  await expect(page.getByLabel("Mode avec salles")).toBeChecked();
  await expect(page.getByText(/Mode avec salles : un planning n'est complet/)).toBeVisible();
});

test("affectation manuelle : capacité refusée, salle compatible acceptée", async () => {
  await nav("Emplois du temps").click();
  await page.getByRole("button", { name: "Ajouter un cours" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Matière").selectOption({ label: "SVT et physique-chimie — reste 6h / cycle" });
  const room = dialog.getByLabel("Salle", { exact: true });
  const labValue = await room.locator("option", { hasText: "Labo" }).getAttribute("value");
  await expect(room.locator("option", { hasText: "Labo" })).toContainText("24 places pour 28 élèves");
  await room.selectOption(labValue!);
  await dialog.getByRole("button", { name: "Ajouter" }).click();
  await expect(page.locator(".toast-error")).toContainText("places");
  await expect(lessons()).toHaveCount(0);
  // Français en Salle 1, imposée.
  await dialog.getByLabel("Matière").selectOption({ index: 0 });
  const s1 = await room.locator("option", { hasText: "Salle 1" }).getAttribute("value");
  await room.selectOption(s1!);
  await dialog.getByLabel(/Salle imposée/).check();
  await dialog.getByRole("button", { name: "Ajouter" }).click();
  await expect(lessons()).toHaveCount(1);
  await expect(lessons().first()).toContainText("S1*");
});

test("génération en mode avec salles et contrôle", async () => {
  await page.getByRole("button", { name: "Générer…" }).click();
  await page.getByLabel(/Toutes les classes/).check();
  await page.getByRole("button", { name: "Lancer la génération" }).click();
  await expect(page.getByRole("button", { name: "Lancer la génération partielle" })).toBeVisible({ timeout: 60_000 });
  // Le labo est trop petit pour 6A : impossibilité démontrée pour 6A seulement.
  await expect(page.locator(".outcome-kind")).toContainText("Impossibilité démontrée");
  await expect(page.locator(".modal").getByText(/aucune salle active, compatible/).first()).toBeVisible();
  await page.getByRole("button", { name: "Lancer la génération partielle" }).click();
  await expect(page.getByRole("button", { name: "Accepter la proposition" })).toBeVisible({ timeout: 60_000 });
  await expect(page.locator(".outcome-kind")).toContainText("Proposition partielle");
  await page.getByRole("button", { name: "Accepter la proposition" }).click();
  await expect(lessons().first()).toBeVisible();
  // Le cours à salle imposée est conservé.
  await expect(page.locator(".tt-lesson", { hasText: "S1*" })).toHaveCount(1);
  // Vue par salle : le labo n'accueille que 6B (effectif inconnu).
  await page.getByRole("button", { name: "Salle", exact: true }).click();
  await page.getByLabel("Salle", { exact: true }).selectOption({ label: "Labo (LAB)" });
  const n = await lessons().count();
  expect(n).toBeGreaterThan(0);
  for (let i = 0; i < n; i++) await expect(lessons().nth(i)).toContainText("6B");
  // Contrôle du planning actuel : aucune contrainte obligatoire violée, donc aucune
  // erreur de salle (conflit, capacité, type, disponibilité…).
  await nav("Validation").click();
  const planning = page.getByRole("region", { name: "Contraintes obligatoires" });
  await expect(planning.getByText("Toutes les contraintes obligatoires des classes sont respectées.")).toBeVisible();
  await expect(planning.locator(".issue-code", { hasText: /^SALLE_/ })).toHaveCount(0);
  // Contrôles préalables à une nouvelle génération (chargés à part) : l'impossibilité
  // démontrée pour 6A (labo trop petit) reste signalée, et elle seule.
  const precheck = page.getByRole("region", { name: "Contrôles avant génération" });
  await expect(precheck).toHaveAttribute("aria-busy", "false");
  const roomIssues = precheck.locator(".issue", { has: page.locator(".issue-code", { hasText: /^SALLE_/ }) });
  await expect(roomIssues).toHaveCount(1);
  await expect(roomIssues.locator(".issue-code")).toHaveText("SALLE_AUCUNE_COMPATIBLE");
  await expect(roomIssues).toContainText("6A");
  await expect(roomIssues).toContainText("SVT et physique-chimie");
});

test("salle attitrée d'un professeur (préférence)", async () => {
  await nav("Professeurs").click();
  await page.getByRole("button", { name: "Ajouter un professeur" }).click();
  await page.getByPlaceholder("Mme Martin", { exact: true }).fill("M. Attitré");
  await page.getByPlaceholder("MAR", { exact: true }).fill("ATT");
  await page.getByLabel("Salle attitrée").selectOption({ label: "Salle 2" });
  await page.locator("section.card").getByRole("button", { name: "Enregistrer", exact: true }).click();
  await expect(page.locator("tr", { hasText: "M. Attitré" }).locator("td").nth(4)).toHaveText("S2");
});

test("sauvegarde et réouverture avec salles", async () => {
  await nav("Emplois du temps").click();
  await page.getByRole("button", { name: "Classe", exact: true }).click();
  const before = await page.locator(".tt-lesson").allTextContents();
  await page.locator(".sidebar-project").getByRole("button", { name: "Enregistrer" }).click();
  await expect(page.locator(".dirty")).toHaveCount(0);
  await nav("Projets").click();
  await page.getByRole("button", { name: "Fermer le projet" }).click();
  await page.locator("tr", { hasText: PROJECT }).getByRole("button", { name: "Ouvrir" }).click();
  await nav("Emplois du temps").click();
  await page.getByRole("button", { name: "Classe", exact: true }).click();
  await expect.poll(async () => page.locator(".tt-lesson").allTextContents()).toEqual(before);
  await nav("Salles").click();
  await expect(page.getByRole("cell", { name: "LAB Labo" })).toBeVisible();
  await expect(page.getByLabel("Mode avec salles")).toBeChecked();
  await nav("Classes").click();
  await expect(page.getByLabel("Effectif de 6A")).toHaveValue("28");
  await nav("Professeurs").click();
  await expect(page.locator("tr", { hasText: "M. Attitré" }).locator("td").nth(4)).toHaveText("S2");
});

test("exports CSV et HTML imprimable", async () => {
  await nav("Emplois du temps").click();
  await page.getByRole("button", { name: "Exporter…" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel(/Par salle/).check();
  await dialog.getByLabel("Semaine paire", { exact: true }).check();
  const [html] = await Promise.all([page.waitForEvent("download"), dialog.getByRole("button", { name: "Exporter" }).click()]);
  const htmlText = await (await html.createReadStream()).toArray().then((chunks) => Buffer.concat(chunks).toString("utf8"));
  expect(html.suggestedFilename()).toMatch(/-salles\.html$/);
  expect(htmlText).toContain("<!DOCTYPE html>");
  expect(htmlText).toContain("Salle Labo");
  expect(htmlText).toContain("semaine paire");
  await page.getByRole("button", { name: "Exporter…" }).click();
  await page.getByRole("dialog").getByLabel(/CSV pour tableur/).check();
  const [csv] = await Promise.all([page.waitForEvent("download"), page.getByRole("dialog").getByRole("button", { name: "Exporter" }).click()]);
  const csvText = await (await csv.createReadStream()).toArray().then((chunks) => Buffer.concat(chunks).toString("utf8"));
  expect(csvText.replace(/^﻿/, "").split("\r\n")[0]).toBe("Classe;Professeur;Salle;Jour;Début;Fin;Matière;Occurrence;Public;Groupe;Alignement");
  expect(csvText).toContain(";Labo;");
});
