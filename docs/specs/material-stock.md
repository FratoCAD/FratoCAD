# Additional materials (stock1a)

Use the existing material table, precedence and file format. Add exact names, no patterns.
A new spelling must match the whole input, even in an unedited imported copy. Otherwise
"ash" in "fly ash concrete" would name wood, not concrete. User rows keep word matching.
Unedited copies of the three rows with changed aliases take their current aliases before indexing.
Only S355 leaves its old row, including in otherwise unchanged copies of the old steel row.
An edited copy keeps its aliases. Dry screed and brick infill are names for existing rows.
Values are estimates for the drawn solid (not the envelope of a fold or the laid area).
They do not assign a grade, approve a product or account for moisture, decay, fasteners or joints.
Where a range represents comparable cases use its middle unless a grade or band is specified.
No stock dimensions, sd or prices inferred. Dashes mean unknown; no inheritance from neighbours.
Sources checked 2026-12-29. Numbers in brackets below identify public references, not stock codes.

Material | kg/m³ | λ W/(m·K) | µ wet:dry | c J/(kg·K) | Basis
---|---:|---:|---:|---:|---
Laminated solid timber C24 | 450 | .13 | 40 | 1600 | [1][s1], [2][s2] C24 softwood; beam λ and µ, solid softwood mass and heat capacity.
Glulam GL24c | 400 | .12 | - | 1600 | [3][s3], [2][s2] Combined; mean density. Softwood thermal estimate (450 band).
Glulam GL28h | 460 | .12 | - | 1600 | [3][s3], [2][s2] Homogeneous; mean density. Softwood thermal estimate (450 band).
Glulam GL32h | 490 | .13 | - | 1600 | [3][s3], [2][s2] Homogeneous; mean density. Softwood thermal estimate (500 band).
Glulam GL32c | 440 | .12 | - | 1600 | [3][s3], [2][s2] Combined; mean density. Softwood thermal estimate (450 band).
Silver fir | 455 | .125 | - | 1600 | [4][s4], [5][s5], [2][s2] Mean of 450/460 and .12/.13 (softwood); c for solid wood.
Beech | 715 | .19 | - | 1600 | [6][s6], [5][s5], [2][s2] Mean of 720/710 and .18/.20 (hardwood); c for solid wood.
Ash | 695 | .19 | - | 1600 | [7][s7], [5][s5], [2][s2] Mean of 690/700 and .18/.20 (hardwood); c for solid wood.
Robinia | 765 | .20 | - | 1600 | [8][s8], [5][s5], [2][s2] Mean of 790/740; species λ; c for solid wood.
Sweet chestnut | 610 | .20 | - | 1600 | [9][s9], [5][s5], [2][s2] Mean of 600 and midpoint of 570–660, rounded to tens; species λ; solid wood c.
Beech LVL | 730 | - | - | - | [58][s58] Research specimen mean at 8.1% moisture; no grade.
Thermally modified spruce | 409 | - | - | - | [59][s59] Spruce treated at 180 °C, mean at 4.2% moisture.
Thermally modified ash | 621 | - | - | - | [10][s10] Ash only: 690 less typical 10%.
Reclaimed softwood timber | 450 | .12 | - | 1600 | [2][s2] Sound dry softwood estimate; no strength grading or age correction.
Historic oak half-timbering | 710 | .19 | - | 1600 | [5][s5], [2][s2] Sound oak; mean of .20 and hardwood .18. No age correction.
Three-layer solid wood panel | 500 | .13 | - | - | [11][s11] Solid wood panel, 500 band.
Vapour-open wood fibre sheathing | 190 | .045 | 2:5 | 2100 | [12][s12], [13][s13] Soft fibre board, 190 band; µ and c for boards. No weather rating.
Birch plywood | 680 | .17 | - | - | [14][s14], [15][s15] Birch; λ for plywood in the 700 band.
Fire-resistant gypsum board (Type DF) | 800 | .25 | 4:10 | - | [16][s16], [17][s17] Board midpoint 600–1000; generic gypsum properties, not a fire rating.
Moisture-resistant gypsum board (Type H2) | 800 | .25 | 4:10 | - | [16][s16], [17][s17] Board midpoint 600–1000; generic gypsum properties, not exposure approval.
High-density gypsum board 15 mm | 893 | .25 | 4:10 | - | [60][s60], [17][s17] 15 mm high-density specimens; generic gypsum λ and µ.
Light clay building board | 500 | .14 | 5:10 | - | [18][s18], [19][s19] Light clay board; µ for clay.
Fibre cement board | 1325 | .30 | - | - | [20][s20] Midpoint 1150–1500; flat panel.
HPL compact facade panel | 1350 | - | - | - | [21][s21] Association average, compact laminate.
Cement-bonded particleboard | 1200 | .23 | 30:50 | - | [22][s22] Cement-bonded board.
Hardboard (HB) | 1000 | .22 | 97.3:147.2 | 1700 | [23][s23] Wet-process board; µ measured at 1011.
Light glass wool 040 | 20 | .04 | - | - | [12][s12] Light glass wool.
Rigid wood fibre roof board | 190 | .045 | 2:5 | 2100 | [12][s12], [13][s13] Dense soft fibre board, 190 band; µ and c for boards.
Wood fibre render carrier board | 175 | .042 | 2:5 | 2100 | [24][s24], [13][s13] Render board, midpoint 160–190; lower λ bound, µ and c for boards.
Wood fibre floor insulation board | 135 | .04 | 2:5 | 2100 | [24][s24], [13][s13] Universal floor board, midpoint 110–160; µ and c for boards. Not an acoustic rating.
Blown-in wood fibre insulation | 37.5 | .04 | 1:2 | 2100 | [13][s13] Blown fill, midpoint 30–45.
EPS 032 (graphite-enhanced) | 17 | .032 | 20:100 | - | [25][s25], [26][s26] Grey EPS study case, µ for grey EPS.
EPS 040 | 20 | .04 | 20:100 | - | [12][s12], [27][s27] Expanded polystyrene; µ for EPS.
PIR insulation core | 30 | .026 | - | - | [28][s28] Core only, midpoint .023–.029, no facings.
Phenolic foam insulation board | 40 | .022 | 10:40 | - | [29][s29] Resol, 022 grade at low end of .022–.025.
Calcium silicate insulation board | 245 | .065 | 5:20 | - | [30][s30] Midpoint 200–290.
Cellular glass board | 132.5 | .036 | - | - | [31][s31] Midpoint 100–165; no numerical µ for joints.
Cellular glass gravel | 187.5 | .0975 | 1:5 | - | [32][s32] Loose fill midpoints 125–250 and .075–.120.
Expanded perlite loose fill | 95 | .051 | 3 | - | [12][s12], [33][s33], [34][s34] Mean of 90/100 and .050/.052; µ for perlite.
Expanded clay loose fill | 350 | .14 | 2:8 | - | [12][s12], [35][s35] Loose fill, midpoint .10–.18; µ for expanded clay.
Hemp fibre insulation | 40 | .042 | 1:2 | 1950 | [30][s30], [36][s36] Batt estimate; 40 and .042 from separate batt cases; c midpoint 1600–2300.
Flax fibre insulation | 35 | .038 | 1:2 | 1925 | [37][s37] Midpoints 30–40, .036–.040, 1550–2300.
Jute fibre insulation | 35 | .0385 | 1:2 | - | [38][s38] Midpoints 30–40 and .037–.040.
Sheep's wool insulation | 55 | .0395 | 1:2 | 1515 | [39][s39] Midpoints 20–90, .037–.042, 1300–1730.
Expanded cork insulation board | 120 | .04 | 5:10 | 1800 | [40][s40] Expanded board only.
Reed insulation board | 150 | .06 | 3:6.5 | 1250 | [41][s41] Board; midpoint .055–.065; mean of 1200/1300.
Straw bales (heat across stalks) | 100 | .049 | 2 | 2000 | [42][s42], [43][s43] Midpoint 85–115; heat across stalks.
Seaweed insulation | 70 | .0425 | 1:2 | 2502 | [44][s44] Midpoints 65–75 and .039–.046.
Vacuum insulation panel | 165 | - | - | - | [61][s61] Midpoint 150–180; no centre-of-panel value for an assembly.
Vertically perforated brick (800 kg/m³) | 800 | .25 | - | - | [18][s18] Perforated brick, 800 band.
Vertically perforated brick (1200 kg/m³) | 1200 | .44 | - | - | [18][s18], [33][s33] Mean of .38/.50 at 1200.
Historic solid clay brick masonry | 1700 | .76 | - | - | [45][s45] Solid brick estimate; no allowance for age.
Clinker brick masonry | 2000 | 1.045 | - | - | [45][s45], [33][s33] Mean of 1.13/.96 at 2000.
Calcium silicate masonry 2000 | 2000 | 1.10 | - | - | [33][s33] Sand-lime, 2000 band.
Calcium silicate masonry 1400 | 1400 | .70 | - | - | [33][s33] Sand-lime, 1400 band.
Aerated concrete masonry 350 | 350 | .09 | - | - | [46][s46] Class 2, density class .35.
Aerated concrete masonry 600 | 600 | .16 | - | - | [46][s46] Class 4, density class .60.
Solid pumice block masonry | 800 | .31 | - | - | [33][s33] Solid natural pumice block.
Lightweight concrete block masonry | 1000 | .49 | - | - | [33][s33] Hollow lightweight block.
Sandstone | 2375 | 1.95 | - | - | [33][s33] Midpoints 2150–2600 and 1.6–2.3.
Limestone | 2250 | 2.5 | - | - | [33][s33] Midpoint 2000–2500.
Granite | 2800 | 3.5 | - | - | [33][s33] Granite.
Slate stone | 2750 | 2 | - | 800 | [47][s47] Midpoint 2700–2800; slate body.
Heavy rubble stone masonry | 2800 | - | - | - | [48][s48] Heavy rubble wall example, not a particular rock.
Straw clay infill | 1400 | .59 | 5:10 | - | [19][s19] Straw clay only; exclude timber or rods.
Light clay | 800 | .25 | 5:10 | - | [19][s19] Light earth at 800.
Unfired clay brick masonry | 1800 | .91 | 5:10 | - | [19][s19] Earth blocks at 1800.
Rammed earth | 2000 | 1.1 | 5:10 | - | [19][s19] Compacted earth at 2000.
Calcium sulphate screed (anhydrite) | 1975 | 1.2 | 10 | - | [49][s49], [12][s12] Mean of midpoint 1800–2100 and 2000; λ and µ for CA.
Mastic asphalt screed | 2300 | .75 | 50000 | 1010 | [50][s50], [12][s12] [62][s62] Screed density; λ mean of .70/.80; µ quoted at 30 mm, c from association.
Ceramic floor tiles | 2000 | 1.2 | - | - | [51][s51] Ceramic only.
Solid hardwood parquet | 745 | .18 | - | 1600 | [51][s51], [12][s12], [2][s2] Solid parquet; hardwood across grain; solid wood c.
Softwood floorboards | 500 | .13 | - | 1600 | [2][s2] Solid softwood at 500.
DPL laminate flooring | 550 | .15 | - | - | [51][s51] Direct-pressure laminate only.
Natural stone floor slabs | 2600 | 2.3 | - | - | [51][s51] Generic stone slab.
Linoleum flooring | 1150 | .18 | - | - | [51][s51] Plain linoleum.
Cork flooring | 300 | .06 | - | - | [12][s12] Cork sheet.
Polyamide carpet | 660 | .08 | - | - | [51][s51] Polyamide pile.
Clay pantiles | 1800 | .70 | - | - | [18][s18] Clay body; no overlaps.
Clay plain tiles (beaver tail) | 1800 | .70 | - | - | [18][s18] Clay body; no overlaps.
Concrete roof tiles | 2100 | 1.4 | - | - | [18][s18] Concrete tile body.
Roofing slate | 2750 | 2 | - | 800 | [47][s47] Midpoint 2700–2800; slate body.
Standing seam titanium zinc roofing | 7200 | - | - | - | [52][s52] Rolled titanium zinc body.
Standing seam aluminium roofing | 2700 | 220 | - | 920 | [63][s63] for c, [53][s53], [54][s54] Aluminium sheet, λ at 0 °C.
Standing seam copper roofing | 8960 | 380 | - | 390 | [63][s63] for c, [53][s53], [54][s54] Copper sheet, λ at 20 °C.
Standing seam steel roofing | 7850 | 50 | - | - | [55][s55], [54][s54] Structural steel sheet; λ for 0.2% carbon; coating excluded.
Trapezoidal steel sheet | 7850 | 50 | - | - | [55][s55], [54][s54] Structural steel sheet; λ for 0.2% carbon; exclude voids.
Fibre cement roofing slates | 2000 | .6 | - | - | [18][s18] Dense fibre cement sheet; no overlaps.
Corrugated fibre cement sheet | 2000 | .6 | - | - | [18][s18] Dense fibre cement sheet; exclude profile voids.
Larch roof shingles | 595 | .13 | - | 1600 | [5][s5], [56][s56], [2][s2] Larch body, mean of 590/600; c for solid wood. No overlaps.
Reed thatch | 150 | - | - | - | [64][s64] Laid reed, 45 kg/m² at 300 mm. No board properties.
Synthetic resin render | 1100 | .70 | 50:200 | - | [62][s62], [33][s33] Resin render.
Structural steel S355 | 7850 | 50 | - | - | [55][s55], [54][s54] Structural steel; λ estimate for 0.2% carbon.
Galvanised steel | 7850 | 50 | - | - | [55][s55], [54][s54] Structural steel core; λ for 0.2% carbon, coating excluded.
Nickel-chromium stainless steel | 7700 | 13 | - | - | [12][s12] Nickel-chromium stainless, not a particular grade.
Titanium zinc | 7200 | - | - | - | [52][s52] Rolled titanium zinc.
Copper | 8960 | 380 | - | 390 | [63][s63] for c, [53][s53], [54][s54] Copper, λ at 20 °C.
Lead | 11340 | 35 | - | 130 | [63][s63] for c, [53][s53], [54][s54] Lead, λ at 20 °C.
Solid polycarbonate | 1210 | .205 | - | 1250 | [57][s57] Solid only; midpoints 1200–1220, .19–.22 and 1200–1300.
Acrylic glass (PMMA) | 1180 | .184 | - | - | [33][s33] Solid acrylic only.

[s1]: https://informationsdienst-holz.de/fileadmin/Publikationen/6_Arbeitshilfen/KVH/00-KVH_Duo_Triobalken_04_16.pdf
[s2]: https://www.dataholz.eu/fileadmin/dataholz/media/baustoffe/Datenblaetter_de/vh_de_01.pdf
[s3]: https://www.structuralbasics.com/glulam-strength-stiffness/
[s4]: https://holzvomfach.de/fachwissen-holz/holz-abc/tanne/
[s5]: https://informationsdienst-holz.de/fileadmin/Publikationen/2_Holzbau_Handbuch/R04_T01_F01_Holz-als-konstruktiver-Baustoff_2008-12.pdf
[s6]: https://holzvomfach.de/fachwissen-holz/holz-abc/buche/
[s7]: https://holzvomfach.de/fachwissen-holz/holz-abc/esche/
[s8]: https://holzvomfach.de/fachwissen-holz/holz-abc/robinie/
[s9]: https://holzvomfach.de/fachwissen-holz/holz-abc/edelkastanie/
[s10]: https://www.dataholz.eu/anwendungen/planungshilfe-holzbelaege/dokumente/holzartenblaetter/thermoesche.terrasse.pdf
[s11]: https://www.dataholz.eu/fileadmin/dataholz/media/baustoffe/Datenblaetter_de/swp.de_01.pdf
[s12]: https://www.afb.bz/efs_de/assets/downloads/allgemein/waermeleitzahlen-von-baustoffen.pdf
[s13]: https://baustoffe.fnr.de/daemmstoffe/materialien/holzfasern/
[s14]: https://www.fnr.de/fileadmin/projektdatenbank/2220HV038A.pdf
[s15]: https://www.dataholz.eu/fileadmin/dataholz/media/baustoffe/Datenblaetter_de/bfu_de_01.pdf
[s16]: https://www.dataholz.eu/fileadmin/dataholz/media/baustoffe/Datenblaetter_de/gk_de_200921.pdf
[s17]: https://www.gips.de/loesungen/gipsplatten-und-gipsfaserplatten/baustoffe/technische-eigenschaften
[s18]: https://www.ibo.at/fileadmin/ibo/materialoekologie/massivbaustoffe2013.pdf
[s19]: https://www.umwelt-online.de/regelwerk/cgi-bin/suchausgabe.cgi?pfad=%2Fbau%2Flaender%2Fnds%2Flehmbaureg.htm&such=Wassergehalt
[s20]: https://www.dataholz.eu/fileadmin/dataholz/media/baustoffe/Datenblaetter_de/fc_de.pdf
[s21]: https://www.pro-hpl.org/assets/uploads/prohpl/files/Umweltprodukterkla_rung.pdf
[s22]: https://www.dataholz.eu/fileadmin/dataholz/media/baustoffe/Datenblaetter_de/spz_de_01.pdf
[s23]: https://www.dataholz.eu/fileadmin/dataholz/media/baustoffe/Datenblaetter_de/hb_de_01.pdf
[s24]: https://www.ressource-deutschland.de/fileadmin/user_upload/1_Themen/h_Publikationen/Kurzanalysen/Kurzanalyse_Nr._7_Ressourceneffizienz_der_Daemmstoffe_im_Hochbau_3._Auflage_C1.pdf
[s25]: https://mediatum.ub.tum.de/doc/1325463/922595.pdf
[s26]: https://www.baunetzwissen.de/daemmstoffe/fachwissen/daemmstoffe/graues-eps-5469400
[s27]: https://www.baunetzwissen.de/daemmstoffe/fachwissen/daemmstoffe/expandiertes-polystyrol-eps-152198
[s28]: https://www.baunetzwissen.de/daemmstoffe/fachwissen/daemmstoffe/polyisocyanurat-hartschaum-pir-3329963
[s29]: https://www.baunetzwissen.de/daemmstoffe/fachwissen/daemmstoffe/resol-hartschaumplatten-846314
[s30]: https://abn-archiv.energy4climate.nrw/_database/_data/datainfopool/Saena_Gebaeudedaemmung.pdf
[s31]: https://www.baunetzwissen.de/daemmstoffe/fachwissen/daemmstoffe/schaumglas-152164
[s32]: https://www.baunetzwissen.de/daemmstoffe/fachwissen/daemmstoffe/schaumglasschotter-1533653
[s33]: https://www.schweizer-fn.de/stoff/wleit_isolierung/wleit_isolierung.php
[s34]: https://www.baunetzwissen.de/daemmstoffe/fachwissen/daemmstoffe/blaehperlit-152166
[s35]: https://www.baunetzwissen.de/daemmstoffe/fachwissen/daemmstoffe/blaehton-152190
[s36]: https://baustoffe.fnr.de/daemmstoffe/materialien/hanf
[s37]: https://baustoffe.fnr.de/daemmstoffe/materialien/flachs
[s38]: https://baustoffe.fnr.de/daemmstoffe/materialien/jute
[s39]: https://baustoffe.fnr.de/daemmstoffe/materialien/schafwolle
[s40]: https://baustoffe.fnr.de/daemmstoffe/materialien/kork
[s41]: https://baustoffe.fnr.de/daemmstoffe/materialien/schilfrohr
[s42]: https://baustoffe.fnr.de/daemmstoffe/materialien/stroh
[s43]: https://fasba.de/bauen-mit-stroh/eigenschaften-technische-daten/
[s44]: https://baustoffe.fnr.de/daemmstoffe/materialien/seegras
[s45]: http://www.virtuelles-dach.com/_lccms_/_02233/Wrmeleitfhigkeit-Rohdichten.htm
[s46]: https://www.bv-porenbeton.de/pdfs/handbuch/PB-HB_BVP_7-Auflage-2018_Kap5-Waerme.pdf
[s47]: https://www.baunetzwissen.de/schiefer/fachwissen/werkstoff-schiefer/bauphysikalische-eigenschaften-164392
[s48]: https://www.fnr.de/fileadmin/allgemein/pdf/broschueren/Broschuere_Altbausanierung_Nachdruck_2020_web.pdf
[s49]: https://www.gips.de/loesungen/calciumsulfat-fliessestrich/baustoffe/technische-eigenschaften
[s50]: https://mastic-asphalt.eu/de/gussasphalt/bauphysikalische-daten
[s51]: https://www.ibo.at/fileadmin/ibo/materialoekologie/belaege2013.pdf
[s52]: https://www.haustechnikdialog.de/SHKwissen/1038/Titanzink
[s53]: https://stoffdaten-online.de/metalle/
[s54]: https://www.schweizer-fn.de/stoff/wleit_metall/wleit_metall.php
[s55]: https://www.furleyengineering.co.uk/toolkit/materials/Materials-Structural-Steel-Eurocode.html
[s56]: https://informationsdienst-holz.de/fileadmin/forschung_wissenschaft/0217600834.pdf
[s57]: https://en.wikipedia.org/wiki/Polycarbonate
[s58]: https://www.research-collection.ethz.ch/server/api/core/bitstreams/55fa42f9-2102-4cec-a4ef-4e2ceaf5507b/content
[s59]: https://bioresources.cnr.ncsu.edu/wp-content/uploads/2016/06/BioRes_10_1_1790_Gasparik_BH_Impact_Therm_Mod_Spruce_Screw_Withdrawal_Strength_6470.pdf
[s60]: https://discovery.ucl.ac.uk/id/eprint/1496932/1/2016%20Petrone%20et%20al%20JMCE%20-%20accepted%20version.pdf
[s61]: https://www.baunetzwissen.de/daemmstoffe/fachwissen/daemmstoffe/vakuumisolationspaneele-899259
[s62]: https://www.ziegel.de/sites/default/files/2024-02/GEG_Leitfaden_2023.pdf
[s63]: https://www.physik.uni-hamburg.de/en/inf/ag-pearson/lehre/_dokumente/physics1-biology-lecture-14dec2018.pdf
[s64]: https://www.fh-muenster.de/forschungskooperationen/r2q/downloads/3_5_2_Baukonstruktionskatalog.pdf
