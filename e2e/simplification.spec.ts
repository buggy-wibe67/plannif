// Parcours simplifié : nombre de classes → création automatique → modification d'une
// attribution → recalcul → génération → enregistrement → réouverture ; puis
// changement du nombre de classes. Base de test temporaire.

import { expect, test, type Page } from "@playwright/test";

test.describe.configure({ mode: "serial" });

const PROJECT = `Collège Simple ${Date.now()}`;
let page: Page;

test.beforeAll(async ({ browser }) => {
  page = await browser.newPage();
  await page.goto("/");
});

test.afterAll(async () => {
  await page.close();
});

const nav = (label: string) => page.locator("nav").getByRole("button", { name: label, exact: true });
const card = (name: string) => page.locator(`[data-teacher="${name}"]`);
const undoBtn = () => page.locator(".history-buttons button").nth(0);

test("création automatique à partir du nombre de classes", async () => {
  await nav("Projets").click();
  await page.getByRole("button", { name: "Créer un collège" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Nom du projet").fill(PROJECT);
  for (const [l, n] of [
    ["6e", "2"],
    ["5e", "0"],
    ["4e", "2"],
    ["3e", "0"],
  ]) {
    await dialog.getByLabel(`Nombre de classes de ${l}`).fill(n);
  }
  await dialog.getByRole("button", { name: "Voir le récapitulatif" }).click();
  // Récapitulatif avant création.
  await expect(dialog).toContainText("4 classes : 6A, 6B, 4A, 4B");
  await expect(dialog).toContainText("salles personnelles");
  await expect(dialog).toContainText("1h30 de SVT + 1h30 de physique-chimie");
  await dialog.getByRole("button", { name: "Créer le collège" }).click();
  await expect(page.locator(".sidebar-project-name")).toHaveText(PROJECT);
  await expect(page.getByRole("heading", { name: "Professeurs et répartition" })).toBeVisible();
  // Exemple : Français 1 — 6A, 6B, 4A, 4B — 18h.
  const f1 = card("Français 1");
  await expect(f1).toContainText("2 classes de 6e + 2 classes de 4e");
  await expect(f1).toContainText("18h");
  await expect(page.getByLabel("Salle de Français 1")).toHaveValue("Salle Français 1");
  // Petite matière : service incomplet signalé, sans bloquer.
  await expect(card("Arts plastiques 1")).toContainText("4h affectées, 14h manquantes pour atteindre la cible de 18h.");
});

test("modification d'une attribution, conservée par un recalcul", async () => {
  await page.getByRole("button", { name: "Ajouter un professeur de Mathématiques" }).click();
  await expect(card("Mathématiques 2")).toBeVisible();
  await page.getByLabel("Attribuer une classe à Mathématiques 2").selectOption({ label: "6A (actuellement Mathématiques 1)" });
  await expect(card("Mathématiques 2").locator(".class-chip.fixed")).toContainText("6A");
  await expect(undoBtn()).toHaveAttribute("title", /Attribution d'une classe/);
  // Recalcul complet : aperçu puis application ; 6A reste à Mathématiques 2 (fixée).
  await page.getByRole("button", { name: "Recalculer la répartition…" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("Les attributions fixées ne changent pas");
  await dialog.getByRole("button", { name: "Appliquer cette répartition" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(card("Mathématiques 2").locator(".class-chip.fixed")).toContainText("6A");
  // Renommer un professeur et sa salle.
  await page.getByLabel("Nom de Français 1").fill("Mme Durand");
  await page.getByLabel("Nom de Français 1").blur();
  await expect(card("Mme Durand")).toBeVisible();
  await page.getByLabel("Salle de Mme Durand").fill("Salle 12");
  await page.getByLabel("Salle de Mme Durand").blur();
  await expect(undoBtn()).toHaveAttribute("title", /Renommage d'un professeur/);
});

test("génération, enregistrement et réouverture", async () => {
  await page.getByRole("button", { name: "Continuer : emplois du temps" }).click();
  await page.getByRole("button", { name: "Générer…" }).click();
  await page.getByLabel(/Toutes les classes/).check();
  await page.getByRole("button", { name: "Lancer la génération" }).click();
  await expect(page.getByRole("button", { name: "Accepter la proposition" })).toBeVisible({ timeout: 60_000 });
  await expect(page.locator(".outcome-kind")).toContainText(/complète/i);
  await page.getByRole("button", { name: "Accepter la proposition" }).click();
  await expect(page.locator(".tt-lesson").first()).toBeVisible();
  await page.locator(".sidebar-project").getByRole("button", { name: "Enregistrer" }).click();
  await expect(page.locator(".dirty")).toHaveCount(0);
  await nav("Projets").click();
  await page.getByRole("button", { name: "Fermer le projet" }).click();
  await page.locator("tr", { hasText: PROJECT }).getByRole("button", { name: "Ouvrir" }).click();
  await nav("Professeurs et répartition").click();
  await expect(card("Mathématiques 2").locator(".class-chip.fixed")).toContainText("6A");
  await expect(page.getByLabel("Salle de Mme Durand")).toHaveValue("Salle 12");
  // Heures placées après génération.
  await expect(card("Mme Durand")).toContainText("placé 18h");
});

test("modification du nombre de classes après création", async () => {
  await nav("Classes").click();
  await page.getByLabel("Classes de 6e").fill("3");
  await page.getByRole("button", { name: "Voir les conséquences" }).click();
  const panel = page.getByRole("region", { name: "Nombre de classes" });
  await expect(panel).toContainText("Classes ajoutées : 6C.");
  await expect(panel).toContainText("Les noms, salles et attributions existantes sont conservés");
  await panel.getByRole("button", { name: "Appliquer" }).click();
  await expect(page.getByRole("heading", { name: "Professeurs et répartition" })).toBeVisible();
  await expect(undoBtn()).toHaveAttribute("title", /Modification du nombre de classes/);
  await expect(card("Mme Durand")).toBeVisible();
  await expect(page.locator(".class-chip", { hasText: "6C" }).first()).toBeVisible();
  // Laisser un projet enregistré aux fichiers suivants.
  await page.locator(".sidebar-project").getByRole("button", { name: "Enregistrer" }).click();
  await expect(page.locator(".dirty")).toHaveCount(0);
});
