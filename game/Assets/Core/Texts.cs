using System.Collections.Generic;
using System.Linq;
using Mtg.Protocol;

namespace Mtg.Core
{
    /// The texts of the game. The ones in braces are replaced by Tell or by the screens.
    public sealed class Texts
    {
        readonly Dictionary<string, string> all;

        public Texts(string language) => all = (Language = language == "fr" ? "fr" : "en") == "fr" ? French : English;

        public string Language { get; }
        public string this[string key] => all.TryGetValue(key, out var s) ? s : key;

        /// One line that tells an event. The model has already applied it.
        public string Tell(Event e, GameModel m)
        {
            var h = e.Happened ?? new Happened();
            var moved = h.Motions.Select(x => Name(m, x.ToId)).ToList();
            var names = moved.Count > 0 ? moved : h.Ids.Where(id => id != 0).Select(id => Name(m, id)).ToList();
            var known = names.Where(n => n != null).ToList();
            var hidden = names.Count - known.Count;
            if (hidden > 0) known.Add(hidden == 1 ? this["a_card"] : this["some_cards"].Replace("{n}", hidden.ToString()));
            var to = h.Motions.Count > 0 ? h.Motions[0].To : Zone.Unspecified;
            // The texts written by the players come last: they may contain braces.
            return this["event_" + h.Kind]
                .Replace("{name}", "\u0001")
                .Replace("{n}", h.Kind == Happened.Types.Kind.Draw ? h.Motions.Count.ToString() : h.Amount.ToString("+0;-0;0"))
                .Replace("{sides}", h.Amount.ToString())
                .Replace("{rolls}", string.Join(", ", h.Rolls))
                .Replace("{zone}", to == Zone.Unspecified ? "" : this["zone_" + to])
                .Replace("{phase}", m.View.Turn.Phase == Phase.Unspecified ? "" : this["phase_" + m.View.Turn.Phase])
                .Replace("{turn}", m.View.Turn.Number.ToString())
                .Replace("{cards}", known.Count == 0 ? this["nothing"] : string.Join(", ", known))
                .Replace("{seat}", h.Seat == 0 ? "" : "\u0002")
                .Replace("{text}", h.Kind == Happened.Types.Kind.Announce ? Horde(h.Text) : h.Text)
                .Replace("\u0002", h.Seat == 0 ? "" : m.Player(h.Seat).Name)
                .Replace("\u0001", m.Player(e.Actor).Name);
        }

        /// The words of the horde: what it does, then why. "ease fast-loss low-life"
        string Horde(string words)
        {
            var all = words.Split(' ').Select(w => this["horde_" + w]).ToList();
            return all.Count == 1 ? all[0] : $"{all[0]} ({string.Join(", ", all.Skip(1))})";
        }

        static string Name(GameModel m, uint id)
        {
            var name = id == 0 ? null : m.Find(id)?.Card?.Name;
            return string.IsNullOrEmpty(name) ? null : name;
        }

        public static readonly Dictionary<string, string> French = new Dictionary<string, string>
        {
            ["title"] = "Table de jeu",
            ["server"] = "Adresse du serveur", ["email"] = "Adresse mail", ["password"] = "Mot de passe", ["login"] = "Se connecter", ["logout"] = "Se déconnecter",
            ["demo"] = "Test de fluidité (100 cartes)", ["language"] = "English",
            ["your_name"] = "Ton nom à la table", ["games"] = "Parties", ["decks"] = "Decks", ["deck"] = "Deck", ["rules"] = "Version des règles",
            ["create"] = "Créer une partie", ["join"] = "Rejoindre", ["code"] = "Code de la partie", ["open"] = "Ouvrir", ["cancel"] = "Annuler", ["back"] = "Retour",
            ["waiting"] = "Joueurs attendus : {n}. Donne-leur le code {code}", ["active"] = "En cours", ["finished"] = "Terminée",
            ["no_deck"] = "Il te faut d'abord un deck.", ["no_games"] = "Aucune partie.", ["refresh"] = "Actualiser", ["loading"] = "Chargement...",
            ["new_deck"] = "Nouveau deck", ["save"] = "Enregistrer", ["saved"] = "Enregistré", ["search_card"] = "Chercher une carte à ajouter", ["import"] = "Importer une liste",
            ["import_hint"] = "Colle ici une liste, une carte par ligne : 4 Lightning Bolt", ["unknown_lines"] = "Lignes non reconnues :", ["deck_name"] = "Nom du deck", ["format"] = "Format",
            ["board_main"] = "Deck", ["board_side"] = "Réserve", ["board_maybe"] = "À l'essai", ["board_commander"] = "Commandant", ["unsaved"] = "Modifications non enregistrées",
            ["leave_unsaved"] = "Quitter sans enregistrer", ["no_problem"] = "Le deck respecte son format.",
            ["to_land"] = "terrains", ["withdrawn"] = "Carte retirée du catalogue",
            ["connecting"] = "Connexion...", ["offline"] = "Connexion perdue, nouvel essai...", ["away"] = "absent", ["life"] = "Points de vie", ["hand"] = "main", ["library"] = "bibliothèque",
            ["turn"] = "Tour {turn}, à {name}", ["end_turn"] = "Fin du tour", ["pass"] = "Passer", ["untap_all"] = "Tout dégager", ["draw"] = "Piocher", ["shuffle"] = "Mélanger",
            ["look"] = "Regarder {n}", ["look_all"] = "Chercher", ["mill"] = "Meuler {n}", ["hide"] = "Ranger", ["random_discard"] = "Défausser au hasard", ["roll"] = "Dé à {n} faces",
            ["coin"] = "Pièce", ["token"] = "Jeton", ["token_name"] = "Nom du jeton", ["token_type"] = "Type", ["token_size"] = "Force/Endurance", ["concede"] = "Abandonner",
            ["concede_sure"] = "Abandonner la partie ?", ["yes"] = "Oui", ["no"] = "Non", ["leave"] = "Quitter la table", ["chat"] = "Message", ["send"] = "Envoyer", ["more"] = "Plus",
            ["keep"] = "Garder", ["mulligan"] = "Mulligan", ["bottom_cards"] = "Touche {n} carte(s) à mettre sous la bibliothèque", ["attach"] = "Attacher à...", ["pick_target"] = "Touche la carte visée",
            ["won"] = "Tu as gagné !", ["lost"] = "{name} a gagné.", ["poison"] = "Poison", ["close"] = "Fermer", ["fps"] = "{n} images/s, au pire {ms} ms",
            ["to_battlefield"] = "Champ de bataille", ["to_stack"] = "Pile", ["to_hand"] = "Main", ["to_graveyard"] = "Cimetière", ["to_exile"] = "Exil",
            ["to_library_top"] = "Dessus de la bibliothèque", ["to_library_bottom"] = "Dessous de la bibliothèque", ["to_command"] = "Zone de commandement", ["face_down"] = "Jouer face cachée",
            ["tap"] = "Engager", ["untap"] = "Dégager", ["attack"] = "Attaquer", ["stop_attack"] = "Ne plus attaquer", ["block"] = "Bloquer {card}", ["stop_block"] = "Ne plus bloquer",
            ["add_counter"] = "Marqueur +1/+1", ["remove_counter"] = "Retirer +1/+1", ["add_loyalty"] = "Loyauté +1", ["remove_loyalty"] = "Loyauté -1", ["add_damage"] = "Blessure +1", ["remove_damage"] = "Blessure -1",
            ["detach"] = "Détacher", ["turn_up"] = "Mettre face visible", ["turn_down"] = "Mettre face cachée", ["other_face"] = "Autre face", ["copy"] = "Copier", ["give"] = "Donner le contrôle", ["reveal"] = "Montrer",
            ["a_card"] = "une carte", ["some_cards"] = "{n} cartes", ["nothing"] = "aucune carte",
            ["zone_Library"] = "bibliothèque", ["zone_Hand"] = "main", ["zone_Battlefield"] = "champ de bataille", ["zone_Graveyard"] = "cimetière", ["zone_Exile"] = "exil", ["zone_Command"] = "zone de commandement", ["zone_Stack"] = "pile", ["zone_Sideboard"] = "réserve",
            ["phase_Untap"] = "Dégagement", ["phase_Upkeep"] = "Entretien", ["phase_Draw"] = "Pioche", ["phase_Main1"] = "Principale 1", ["phase_Attackers"] = "Attaque", ["phase_Blockers"] = "Blocage", ["phase_Damage"] = "Blessures", ["phase_Main2"] = "Principale 2", ["phase_End"] = "Fin",
            ["event_Draw"] = "{name} pioche {n} carte(s)", ["event_Move"] = "{name} : {cards} vers {zone}", ["event_Shuffle"] = "{name} mélange sa bibliothèque", ["event_Tap"] = "{name} engage {cards}", ["event_Untap"] = "{name} dégage {cards}",
            ["event_Place"] = "{name} déplace {cards}", ["event_Counters"] = "{name} : marqueurs {text} {n} ({cards})", ["event_Life"] = "{name} : points de vie {n}", ["event_TurnOver"] = "{name} retourne {cards}", ["event_Attach"] = "{name} attache ou détache {cards}",
            ["event_Token"] = "{name} crée {cards}", ["event_Control"] = "{name} donne {cards} à {seat}", ["event_Look"] = "{name} regarde sa bibliothèque ({n})", ["event_Reveal"] = "{name} montre {cards}", ["event_Conceal"] = "{name} range ses cartes",
            ["event_DiscardRandom"] = "{name} se défausse au hasard de {cards}", ["event_Mulligan"] = "{name} prend un mulligan", ["event_Keep"] = "{name} garde sa main", ["event_Roll"] = "{name} lance (1 à {sides}) : {rolls}", ["event_Chat"] = "{name} : {text}",
            ["event_Phase"] = "{name} : {phase}", ["event_EndTurn"] = "{name} finit son tour ; tour {turn}", ["event_Pass"] = "{name} passe", ["event_Attackers"] = "{name} attaque : {cards}", ["event_Blockers"] = "{name} bloque : {cards}",
            ["event_Damage"] = "{name} : blessures {n} sur {cards}", ["event_Concede"] = "{name} abandonne", ["event_Announce"] = "{name} : {text}",
            ["mode"] = "Partie", ["mode_sandbox"] = "À deux, l'un contre l'autre", ["mode_horde"] = "Contre la Horde, {n} joueur(s)", ["take_damage"] = "Subir {n}", ["see"] = "Voir {name}",
            ["horde_wait"] = "te laisse le temps de t'installer", ["horde_steady"] = "avance", ["horde_ease"] = "ralentit", ["horde_push"] = "accélère",
            ["horde_fast-loss"] = "vous perdez vos points de vie très vite", ["horde_low-life"] = "il vous reste peu de points de vie", ["horde_overrun"] = "elle est déjà bien plus forte", ["horde_quiet"] = "tout est trop calme",
            ["refused_Malformed"] = "Le serveur n'a pas compris. L'application est peut-être trop ancienne.", ["refused_UnknownObject"] = "Cette carte n'est plus là.", ["refused_NotYours"] = "Cette carte n'est pas à toi.", ["refused_Illegal"] = "Ce n'est pas possible maintenant.", ["refused_GameOver"] = "La partie est finie.", ["refused_Unavailable"] = "Le serveur est occupé : recommence.",
            ["error_unreachable"] = "Le serveur ne répond pas. Vérifie son adresse et ta connexion.", ["error_invalid_request"] = "La demande n'est pas valide.", ["error_card_not_found"] = "Carte introuvable.", ["error_internal"] = "Le serveur a eu un problème.", ["error_unauthorized"] = "Reconnecte-toi.", ["error_invalid_credentials"] = "Adresse mail ou mot de passe incorrect.",
            ["error_registration_closed"] = "Les inscriptions sont fermées.", ["error_invalid_invite"] = "Code d'invitation incorrect.", ["error_invalid_reset_code"] = "Code incorrect ou expiré.", ["error_email_taken"] = "Cette adresse a déjà un compte.", ["error_rate_limited"] = "Trop d'essais : attends un peu.", ["error_item_not_found"] = "Cette ligne n'existe plus.", ["error_variant_exists"] = "Cette ligne existe déjà.",
            ["error_deck_not_found"] = "Ce deck n'existe plus.", ["error_deck_changed"] = "Ce deck a été modifié ailleurs : rouvre-le avant de le changer.", ["error_game_not_found"] = "Cette partie n'existe pas ou plus. Vérifie le code.", ["error_game_full"] = "Cette partie a déjà tous ses joueurs.", ["error_cards_not_allowed"] = "Ces cartes n'existaient pas encore dans cette version des règles :", ["error_engine_unavailable"] = "Le moteur de jeu ne répond pas. Réessaie dans un instant.",
            ["note_no_stack"] = "Pas de pile : les éphémères et interruptions ont leur propre ordre.", ["note_damage_on_stack"] = "Les blessures de combat utilisent la pile.", ["note_mana_burn"] = "Le mana non dépensé blesse à la fin de chaque phase.", ["note_legend_first"] = "Seule la première légende d'un nom reste en jeu.", ["note_legend_all"] = "Deux légendes de même nom sont toutes deux détruites.", ["note_damage_order"] = "L'attaquant ordonne les bloqueurs avant de répartir les blessures.",
            ["mulligan_london"] = "Mulligan : sept cartes, puis une dessous par mulligan pris.", ["mulligan_vancouver"] = "Mulligan : une carte de moins, puis regard sur la première carte.", ["mulligan_paris"] = "Mulligan : une carte de moins à chaque fois.", ["mulligan_first"] = "Mulligan : une seule fois, sans terrain ou avec sept terrains.",
            ["problem_too_few_cards"] = "Pas assez de cartes : {n} sur {limit}", ["problem_too_many_cards"] = "Trop de cartes : {n} pour {limit}", ["problem_sideboard_too_big"] = "Réserve trop grande : {n} pour {limit}", ["problem_too_many_copies"] = "Trop d'exemplaires : {card} ({n} pour {limit})", ["problem_not_legal"] = "Interdite dans ce format : {card}", ["problem_banned"] = "Bannie : {card}",
            ["problem_unknown_card"] = "Carte inconnue", ["problem_unexpected_commander"] = "Ce format n'a pas de commandant", ["problem_no_commander"] = "Il manque un commandant", ["problem_too_many_commanders"] = "Trop de commandants", ["problem_bad_commander"] = "Ne peut pas être commandant : {card}", ["problem_outside_colors"] = "Hors des couleurs du commandant : {card}",
        };

        public static readonly Dictionary<string, string> English = new Dictionary<string, string>
        {
            ["title"] = "Game table",
            ["server"] = "Server address", ["email"] = "Email", ["password"] = "Password", ["login"] = "Log in", ["logout"] = "Log out",
            ["demo"] = "Smoothness test (100 cards)", ["language"] = "Français",
            ["your_name"] = "Your name at the table", ["games"] = "Games", ["decks"] = "Decks", ["deck"] = "Deck", ["rules"] = "Rules version",
            ["create"] = "Create a game", ["join"] = "Join", ["code"] = "Code of the game", ["open"] = "Open", ["cancel"] = "Cancel", ["back"] = "Back",
            ["waiting"] = "Players awaited: {n}. Give them the code {code}", ["active"] = "Under way", ["finished"] = "Finished",
            ["no_deck"] = "You need a deck first.", ["no_games"] = "No games.", ["refresh"] = "Refresh", ["loading"] = "Loading...",
            ["new_deck"] = "New deck", ["save"] = "Save", ["saved"] = "Saved", ["search_card"] = "Find a card to add", ["import"] = "Import a list",
            ["import_hint"] = "Paste a list here, one card per line: 4 Lightning Bolt", ["unknown_lines"] = "Lines not recognized:", ["deck_name"] = "Name of the deck", ["format"] = "Format",
            ["board_main"] = "Deck", ["board_side"] = "Sideboard", ["board_maybe"] = "Maybe", ["board_commander"] = "Commander", ["unsaved"] = "Changes not saved",
            ["leave_unsaved"] = "Leave without saving", ["no_problem"] = "The deck follows its format.",
            ["to_land"] = "lands", ["withdrawn"] = "Card withdrawn from the catalogue",
            ["connecting"] = "Connecting...", ["offline"] = "Connection lost, trying again...", ["away"] = "away", ["life"] = "Life", ["hand"] = "hand", ["library"] = "library",
            ["turn"] = "Turn {turn}, {name}", ["end_turn"] = "End turn", ["pass"] = "Pass", ["untap_all"] = "Untap all", ["draw"] = "Draw", ["shuffle"] = "Shuffle",
            ["look"] = "Look at {n}", ["look_all"] = "Search", ["mill"] = "Mill {n}", ["hide"] = "Put away", ["random_discard"] = "Discard at random", ["roll"] = "{n}-sided die",
            ["coin"] = "Coin", ["token"] = "Token", ["token_name"] = "Name of the token", ["token_type"] = "Type", ["token_size"] = "Power/Toughness", ["concede"] = "Concede",
            ["concede_sure"] = "Concede the game?", ["yes"] = "Yes", ["no"] = "No", ["leave"] = "Leave the table", ["chat"] = "Message", ["send"] = "Send", ["more"] = "More",
            ["keep"] = "Keep", ["mulligan"] = "Mulligan", ["bottom_cards"] = "Touch {n} card(s) to put under the library", ["attach"] = "Attach to...", ["pick_target"] = "Touch the target card",
            ["won"] = "You won!", ["lost"] = "{name} won.", ["poison"] = "Poison", ["close"] = "Close", ["fps"] = "{n} frames/s, worst {ms} ms",
            ["to_battlefield"] = "Battlefield", ["to_stack"] = "Stack", ["to_hand"] = "Hand", ["to_graveyard"] = "Graveyard", ["to_exile"] = "Exile",
            ["to_library_top"] = "Top of library", ["to_library_bottom"] = "Bottom of library", ["to_command"] = "Command zone", ["face_down"] = "Play face down",
            ["tap"] = "Tap", ["untap"] = "Untap", ["attack"] = "Attack", ["stop_attack"] = "Stop attacking", ["block"] = "Block {card}", ["stop_block"] = "Stop blocking",
            ["add_counter"] = "+1/+1 counter", ["remove_counter"] = "Remove +1/+1", ["add_loyalty"] = "Loyalty +1", ["remove_loyalty"] = "Loyalty -1", ["add_damage"] = "Damage +1", ["remove_damage"] = "Damage -1",
            ["detach"] = "Detach", ["turn_up"] = "Turn face up", ["turn_down"] = "Turn face down", ["other_face"] = "Other face", ["copy"] = "Copy", ["give"] = "Give control", ["reveal"] = "Reveal",
            ["a_card"] = "a card", ["some_cards"] = "{n} cards", ["nothing"] = "no card",
            ["zone_Library"] = "library", ["zone_Hand"] = "hand", ["zone_Battlefield"] = "battlefield", ["zone_Graveyard"] = "graveyard", ["zone_Exile"] = "exile", ["zone_Command"] = "command zone", ["zone_Stack"] = "stack", ["zone_Sideboard"] = "sideboard",
            ["phase_Untap"] = "Untap", ["phase_Upkeep"] = "Upkeep", ["phase_Draw"] = "Draw", ["phase_Main1"] = "Main 1", ["phase_Attackers"] = "Attack", ["phase_Blockers"] = "Block", ["phase_Damage"] = "Damage", ["phase_Main2"] = "Main 2", ["phase_End"] = "End",
            ["event_Draw"] = "{name} draws {n} card(s)", ["event_Move"] = "{name}: {cards} to {zone}", ["event_Shuffle"] = "{name} shuffles their library", ["event_Tap"] = "{name} taps {cards}", ["event_Untap"] = "{name} untaps {cards}",
            ["event_Place"] = "{name} moves {cards}", ["event_Counters"] = "{name}: {text} counters {n} ({cards})", ["event_Life"] = "{name}: life {n}", ["event_TurnOver"] = "{name} turns over {cards}", ["event_Attach"] = "{name} attaches or detaches {cards}",
            ["event_Token"] = "{name} creates {cards}", ["event_Control"] = "{name} gives {cards} to {seat}", ["event_Look"] = "{name} looks at their library ({n})", ["event_Reveal"] = "{name} reveals {cards}", ["event_Conceal"] = "{name} puts their cards away",
            ["event_DiscardRandom"] = "{name} discards {cards} at random", ["event_Mulligan"] = "{name} takes a mulligan", ["event_Keep"] = "{name} keeps their hand", ["event_Roll"] = "{name} rolls (1 to {sides}): {rolls}", ["event_Chat"] = "{name}: {text}",
            ["event_Phase"] = "{name}: {phase}", ["event_EndTurn"] = "{name} ends their turn; turn {turn}", ["event_Pass"] = "{name} passes", ["event_Attackers"] = "{name} attacks: {cards}", ["event_Blockers"] = "{name} blocks: {cards}",
            ["event_Damage"] = "{name}: damage {n} on {cards}", ["event_Concede"] = "{name} concedes", ["event_Announce"] = "{name}: {text}",
            ["mode"] = "Game", ["mode_sandbox"] = "Two players, against each other", ["mode_horde"] = "Against the Horde, {n} player(s)", ["take_damage"] = "Take {n}", ["see"] = "See {name}",
            ["horde_wait"] = "leaves you time to settle", ["horde_steady"] = "moves forward", ["horde_ease"] = "slows down", ["horde_push"] = "speeds up",
            ["horde_fast-loss"] = "you are losing life very fast", ["horde_low-life"] = "you have little life left", ["horde_overrun"] = "it is already much stronger", ["horde_quiet"] = "everything is too quiet",
            ["refused_Malformed"] = "The server did not understand. The app may be too old.", ["refused_UnknownObject"] = "This card is no longer there.", ["refused_NotYours"] = "This card is not yours.", ["refused_Illegal"] = "This is not possible now.", ["refused_GameOver"] = "The game is over.", ["refused_Unavailable"] = "The server is busy: do it again.",
            ["error_unreachable"] = "The server does not answer. Check its address and your connection.", ["error_invalid_request"] = "The request is not valid.", ["error_card_not_found"] = "Card not found.", ["error_internal"] = "The server had a problem.", ["error_unauthorized"] = "Log in again.", ["error_invalid_credentials"] = "Wrong email or password.",
            ["error_registration_closed"] = "Registration is closed.", ["error_invalid_invite"] = "Wrong invitation code.", ["error_invalid_reset_code"] = "Wrong or expired code.", ["error_email_taken"] = "This address already has an account.", ["error_rate_limited"] = "Too many tries: wait a little.", ["error_item_not_found"] = "This line no longer exists.", ["error_variant_exists"] = "This line already exists.",
            ["error_deck_not_found"] = "This deck no longer exists.", ["error_deck_changed"] = "This deck was changed elsewhere: open it again before changing it.", ["error_game_not_found"] = "This game does not exist, or no longer does. Check the code.", ["error_game_full"] = "This game already has all its players.", ["error_cards_not_allowed"] = "These cards did not exist yet in this version of the rules:", ["error_engine_unavailable"] = "The game engine does not answer. Try again in a moment.",
            ["note_no_stack"] = "No stack: instants and interrupts have their own order.", ["note_damage_on_stack"] = "Combat damage uses the stack.", ["note_mana_burn"] = "Unspent mana hurts at the end of each phase.", ["note_legend_first"] = "Only the first legend of a name stays in play.", ["note_legend_all"] = "Two legends of the same name are both destroyed.", ["note_damage_order"] = "The attacker orders the blockers before sharing out the damage.",
            ["mulligan_london"] = "Mulligan: seven cards, then one under the library per mulligan taken.", ["mulligan_vancouver"] = "Mulligan: one card less, then a look at the top card.", ["mulligan_paris"] = "Mulligan: one card less each time.", ["mulligan_first"] = "Mulligan: only once, with no land or seven lands.",
            ["problem_too_few_cards"] = "Not enough cards: {n} of {limit}", ["problem_too_many_cards"] = "Too many cards: {n} for {limit}", ["problem_sideboard_too_big"] = "Sideboard too big: {n} for {limit}", ["problem_too_many_copies"] = "Too many copies: {card} ({n} for {limit})", ["problem_not_legal"] = "Not legal in this format: {card}", ["problem_banned"] = "Banned: {card}",
            ["problem_unknown_card"] = "Unknown card", ["problem_unexpected_commander"] = "This format has no commander", ["problem_no_commander"] = "A commander is missing", ["problem_too_many_commanders"] = "Too many commanders", ["problem_bad_commander"] = "Cannot be a commander: {card}", ["problem_outside_colors"] = "Outside the colours of the commander: {card}",
        };
    }
}
