import { useEffect, useState } from "react";
import { api } from "../api/client";
import type { AppInfo } from "../api/types";

export function HelpScreen() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  useEffect(() => {
    api.appInfo().then(setInfo).catch(() => {});
  }, []);
  return (
    <div className="screen help">
      <header className="screen-header">
        <h1>Aide</h1>
        {info && (
          <span className="muted small">
            Version {info.version} · format de projet v{info.format_version} · schéma SQLite v{info.schema_version}
          </span>
        )}
      </header>

      <section className="card warning-card">
        <h2>Limites de cette version (V2.3)</h2>
        <ul>
          <li>
            Professeurs, salles, <strong>groupes</strong> et cours communs à plusieurs classes sont pris en charge, avec un seul professeur et au
            plus une salle par enseignement. Les enseignements partagés entre plusieurs professeurs (co-intervention) ne le sont pas encore.
          </li>
          <li>L'objectif de service d'un professeur est informatif : les écarts sont affichés, sans bloquer la génération.</li>
          <li>
            Le calendrier est un <strong>cycle abstrait de deux semaines</strong> (paire / impaire). Les vacances et les dates réelles ne sont pas
            gérées.
          </li>
          <li>Pas de récréations obligatoires dans cette version.</li>
          <li>Le pas de la grille est de 30 minutes.</li>
          <li>Application hors ligne, sans compte utilisateur : les projets sont enregistrés sur cet ordinateur.</li>
        </ul>
      </section>

      <section className="card">
        <h2>Démarrer simplement</h2>
        <ol>
          <li>
            <strong>Projets → Créer un collège</strong> : nom du projet et nombre de classes de 6e, 5e, 4e et 3e. Un récapitulatif montre ce qui sera
            créé : classes, professeurs (un par matière, « Français 1 »…), une salle personnelle par professeur et une première répartition.
          </li>
          <li>
            <strong>Professeurs et répartition</strong> : vérifiez les services (18h à 21h visés par défaut, en moyenne sur le cycle paire / impaire).
            Attribuez, transférez ou retirez une classe, fixez une attribution (🔒), indiquez un souhait (« 2 sixièmes et 2 quatrièmes »), renommez un
            professeur et sa salle, puis recalculez : les attributions fixées ne changent pas. Un service incomplet (« 4h affectées, 14h manquantes »)
            est une alerte de préparation, pas un conflit.
          </li>
          <li>
            <strong>Emplois du temps → Générer…</strong>, puis acceptez la proposition et enregistrez (Ctrl+S).
          </li>
        </ol>
        <p className="muted small">
          Disponibilités détaillées, salles spécialisées, groupes, alignements et poids d'optimisation sont dans « Réglages avancés » : ils restent pris en
          compte par la génération. Le nombre de classes se modifie dans « Classes » (aperçu des conséquences avant d'appliquer).
        </p>
      </section>

      <section className="card">
        <h2>Groupes, dédoublements et alignements (V2.3)</h2>
        <ul>
          <li>
            Les élèves ne sont pas nommés : chaque classe peut être découpée en <strong>populations</strong> disjointes (6A-1, 6A-2). Une classe non
            découpée forme une seule population. Les effectifs sont facultatifs (vide = inconnu).
          </li>
          <li>
            Un <strong>groupe</strong> réunit des populations d'une ou de plusieurs classes (ex. LV2 espagnol = 6A-1 + 6B-1). Deux cours simultanés
            sont permis seulement si leurs populations sont disjointes ; la classe entière contient toutes ses populations. Deux groupes ne sont
            jamais supposés disjoints à cause de leurs noms.
          </li>
          <li>
            Un enseignement concerne la classe entière ou un groupe, avec sa matière, son professeur, ses salles et son volume. « Répartir une
            matière » remplace le volume de la classe entière au lieu de l'ajouter (pas de doublement). Un cours commun compte pour chaque élève
            concerné, une fois pour le professeur et une fois pour la salle ; deux cours de demi-groupes sont deux séances distinctes.
          </li>
          <li>
            Un <strong>alignement</strong> impose le même jour, la même heure, la même durée et les mêmes semaines à des séances (dédoublement
            sciences / technologie, barrette de langues). Ses séances sont déplacées, verrouillées et supprimées ensemble ; une contradiction (élèves
            ou professeur communs, durée, volume) est expliquée.
          </li>
          <li>
            Déjeuner, trous, charge et volumes sont calculés pour chaque population, sur les cours qu'elle suit réellement. La vue classe affiche les
            cours parallèles côte à côte, avec un filtre par population ou groupe ; une vue par groupe est disponible.
          </li>
        </ul>
      </section>

      <section className="card">
        <h2>Démarrer</h2>
        <ol>
          <li>
            <strong>Projets</strong> : créez un projet (nom, année, nombre de classes par niveau) ou ouvrez le projet de démonstration.
          </li>
          <li>
            <strong>Classes</strong> : renommez, ajoutez ou supprimez des classes ; définissez si besoin des volumes propres à une classe.
          </li>
          <li>
            <strong>Professeurs</strong> puis <strong>Affectations</strong> : créez les professeurs (matières, disponibilités) et affectez-les aux
            enseignements. Rien n'est affecté automatiquement.
          </li>
          <li>
            <strong>Matières et volumes</strong> : ajustez le profil horaire (volumes hebdomadaires moyens), les couleurs, les libellés courts et les
            durées de séance autorisées.
          </li>
          <li>
            <strong>Paramètres et contraintes</strong> : jours travaillés, horaires, créneaux fermés (ex. mercredi après-midi), pause du midi, limite
            de temps de génération.
          </li>
          <li>
            <strong>Emplois du temps</strong> : placez les cours à la main (clic, formulaire, glisser-déposer) ou lancez une génération, puis acceptez
            ou rejetez la proposition.
          </li>
          <li>
            <strong>Validation</strong> : vérifiez les erreurs, les heures restantes et les préférences. Enregistrez (Ctrl+S).
          </li>
        </ol>
      </section>

      <section className="card">
        <h2>Règles appliquées</h2>
        <ul>
          <li>
            Les volumes sont des <strong>moyennes hebdomadaires</strong> : sur le cycle de deux semaines, 4h30 = 9h, 1h30 = 3h, 2h30 = 5h. Une moyenne
            de 1h30 peut s'obtenir avec 1h chaque semaine + 1h une semaine sur deux.
          </li>
          <li>Un cours « toutes les semaines » occupe le même jour et le même horaire en semaine paire et impaire.</li>
          <li>Les chevauchements sont vérifiés sur les semaines réellement concernées.</li>
          <li>
            Pause déjeuner : pour chaque classe et chaque journée de cours, une plage libre continue d'au moins
            1h30 entièrement comprise entre 11h00 et 13h30 (valeurs modifiables) : 11h00–12h30, 11h30–13h00 ou 12h00–13h30 au minimum. Elle peut se situer avant le premier ou après le dernier cours pour une demi-journée, et différer selon la classe et la semaine.
          </li>
          <li>
            Durées initiales : séances de 1h ; 1h30 seulement si la séance se termine à 11h30 ; 2h pour l'EPS ; 30 min désactivées (activables par
            matière).
          </li>
          <li>
            Un déplacement ou une modification qui viole une contrainte obligatoire est refusé avec une explication, et le cours garde sa position.
          </li>
          <li>Un planning incomplet peut être enregistré ; il est signalé « Incomplet ».</li>
        </ul>
      </section>

      <section className="card">
        <h2>Génération automatique</h2>
        <p>
          Le moteur effectue une recherche complète avec retour arrière, classe par classe, et vérifie chaque proposition avec le validateur
          indépendant avant de la présenter. Résultats possibles :
        </p>
        <ul>
          <li>
            <strong>Solution complète valide</strong> : tous les volumes sont placés.
          </li>
          <li>
            <strong>Proposition partielle</strong> : ce n'est pas une solution complète. Soit une solution complète est impossible (démontré) et la
            proposition indique les heures non placées, soit vous avez demandé une <strong>génération partielle</strong> : les classes dont
            l'impossibilité est démontrée (par exemple un professeur dont la charge dépasse ses disponibilités) sont exclues et gardent leur
            planning actuel, les classes indépendantes (sans professeur commun) sont générées.
          </li>
          <li>
            <strong>Impossibilité démontrée</strong> : les contrôles ou la recherche exhaustive prouvent qu'aucune solution complète n'existe.
          </li>
          <li>
            <strong>Limite de temps atteinte</strong> : aucune solution complète trouvée dans le temps imparti. Ce n'est pas une preuve d'impossibilité.
          </li>
          <li>
            <strong>Annulation</strong> : la recherche a été interrompue ; rien n'est modifié. Si une solution complète était déjà trouvée (phase
            d'amélioration), la meilleure proposition reste consultable, sans être appliquée.
          </li>
        </ul>
        <p>
          <strong>Amélioration</strong> : une fois une solution complète trouvée, le temps restant sert à réduire les trous des classes et des
          professeurs, les journées étalées, les déséquilibres et les fractionnements, selon les poids réglables dans « Paramètres ». Les
          contraintes obligatoires et les cours verrouillés restent respectés ; la proposition n'est jamais moins bonne que la première solution
          complète. Le score n'est pas une preuve d'optimalité. L'aperçu compare le planning actuel et la proposition.
        </p>
        <p>
          Deux modes : <strong>classes seules</strong> (comme la V1, les professeurs sont ignorés) et <strong>avec professeurs</strong> (un même
          professeur ne peut pas être à deux endroits, ses disponibilités sont respectées ; les classes qui partagent des professeurs sont
          calculées ensemble). Sans affectations complètes, le résultat n'est jamais présenté comme un emploi du temps complet avec professeurs.
        </p>
        <p>Les cours verrouillés (🔒) sont conservés, ainsi que leur professeur. Le planning actuel n'est remplacé que si vous acceptez la proposition.</p>
      </section>

      <section className="card">
        <h2>Sauvegarde et échanges</h2>
        <ul>
          <li>Enregistrer : bouton « Enregistrer » ou Ctrl+S. Les projets sont conservés dans une base SQLite locale.</li>
          <li>
            Annuler / rétablir : boutons ↶ / ↷ ou Ctrl+Z / Ctrl+Maj+Z (ou Ctrl+Y). Chaque modification du projet ouvert est annulable (cours,
            verrous, affectations, classes, matières, professeurs, paramètres) ; l'acceptation d'une génération est une seule action. L'historique
            (100 actions) est propre au projet ouvert : il est conservé à l'enregistrement et vidé à l'ouverture d'un autre projet ou à la
            fermeture.
          </li>
          <li>Dupliquer, exporter et importer (JSON versionné) depuis l'écran « Projets ». Un import en erreur ne modifie pas le projet ouvert.</li>
        </ul>
      </section>
    </div>
  );
}
